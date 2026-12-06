import CloudKit
import LabFFI

/// A device's engine on the simulated iCloud. It sends and fetches as `CKSyncEngine` does, and
/// reports what came back as the same events, with CloudKit's error codes.
///
/// It runs only when called: nothing is sent or fetched on a schedule, so a test decides when each
/// device syncs. A request the network holds, offline or rate limited, stays pending and in flight,
/// and its answer is reported by whichever later call finds it arrived.
public final class SimulatedSyncEngine: SyncEngine, @unchecked Sendable {
  public var state: any SyncEngineState { store }
  private let store: SimulatedEngineState
  private let server: SimulatedServer
  private let device: UInt32
  private let isShared: Bool
  private weak var delegate: (any SyncEngineDelegate)?
  /// Guards `outstanding`.
  private let lock = NSLock()
  private var outstanding: [UInt64: Outstanding] = [:]

  fileprivate enum Outstanding {
    case save(zone: Zone, records: [CKRecord])
    case delete(zone: Zone, ids: [CKRecord.ID])
    case fetch(zone: Zone)
    case deleteZone(Zone)
  }

  /// `database` is the private or the shared one, the two `CKSyncEngine` syncs. A shared engine
  /// reaches the zones other accounts share with this device's account, and can't make one.
  public init(
    server: SimulatedServer, device: UInt32, database: CKDatabase.Scope = .private,
    stateSerialization: SyncEngineStateSerialization?, delegate: any SyncEngineDelegate
  ) throws {
    precondition(database != .public, "CKSyncEngine doesn't sync the public database")

    var restored = SimulatedState()
    switch stateSerialization?.storage {
    case .simulated(let state): restored = state
    case .cloudKit: throw StateNotForThisEngine()
    case nil: break
    }

    store = SimulatedEngineState(restored)
    self.server = server
    self.device = device
    isShared = database == .shared
    self.delegate = delegate
  }

  public func sendChanges() async throws {
    try await settle()
    await emit(.willSendChanges)

    let savedZones = sendDatabaseChanges()
    if !savedZones.isEmpty {
      await emit(
        .sentDatabaseChanges(
          .init(
            savedZones: savedZones, failedZoneSaves: [], deletedZoneIDs: [],
            failedZoneDeletes: [:])))
    }

    try await sendRecordZoneChanges()
    try await settle()
    await emit(.didSendChanges)
  }

  public func fetchChanges() async throws {
    try await settle()
    await emit(.willFetchChanges)

    let fetching = lock.withLock { Set(outstanding.values.compactMap(\.fetchedZone)) }
    for zone in zonesToFetch() where !fetching.contains(zone) {
      let cursor = store.update { $0.cursors[zone] ?? 0 }
      dispatch(.fetch(zone: zone.name, cursor: cursor), as: .fetch(zone: zone))
    }

    try await settle()
    await emit(.didFetchChanges)
  }

  public func signOut() async {
    await emit(.accountChange(.init(changeType: .signOut)))
    _ = server.icloud.signOut(device: device)
  }

  public func signIn() async {
    _ = server.icloud.signIn(device: device)
    await emit(.accountChange(.init(changeType: .signIn)))
  }

  public func switchAccounts(to account: String) async {
    _ = server.icloud.switchAccounts(device: device, account: account)
    await emit(.accountChange(.init(changeType: .switchAccounts)))
  }

  /// Shares one of this account's zones with every device in `account`, standing in for saving a
  /// zone-wide `CKShare` with that participant. The simulated iCloud has no invitation, so the
  /// participant's shared engine fetches the zone from now on, whether or not its app accepted.
  public func share(
    _ zone: CKRecordZone.ID, with account: String, permission: CKShare.ParticipantPermission
  ) throws {
    precondition(!isShared, "a zone is shared by its owner, from the owner's private database")
    let permission: Permission =
      switch permission {
      case .readOnly: .readOnly
      case .readWrite: .readWrite
      default: preconditionFailure("a participant is shared a zone read-only or read-write")
      }

    let isZoneHeld = server.icloud.shareZone(
      owner: server.icloud.account(device: device), zone: zone.zoneName, participant: account,
      permission: permission)
    if !isZoneHeld {
      throw CKError(.zoneNotFound)
    }
  }

  /// Takes `account` out of a zone this account shared, as removing a participant from the zone's
  /// `CKShare` does. An account that wasn't in it changes nothing.
  public func removeParticipant(_ account: String, from zone: CKRecordZone.ID) {
    precondition(!isShared, "a participant is removed by the zone's owner")
    _ = server.icloud.removeParticipant(
      owner: server.icloud.account(device: device), zone: zone.zoneName, participant: account)
  }

  /// The zones a database change fetch would list. A shared engine adds the shared zones it holds,
  /// so it learns of one that went, as the private engine learns from every zone ever made.
  private func zonesToFetch() -> [Zone] {
    let account = server.icloud.account(device: device)
    guard isShared else {
      return server.knownZones(in: account).map { Zone(owner: CKCurrentUserDefaultName, name: $0) }
    }

    let shared = server.icloud.zonesSharedWith(account: account).map {
      Zone(owner: $0.owner, name: $0.zone)
    }
    let held = store.update { $0.zones }

    return held.union(shared).sorted()
  }

  /// Makes each zone waiting to be saved at once, since the simulated server makes zones outside
  /// the network, and sends each zone deletion. Returns the zones made.
  private func sendDatabaseChanges() -> [CKRecordZone] {
    let pending = store.update { $0.pendingZones }
    let deleting = lock.withLock { Set(outstanding.values.compactMap(\.deletedZone)) }
    var saved: [CKRecordZone] = []

    for change in pending {
      switch change.kind {
      case .save:
        precondition(!isShared, "a zone is made by its owner, in the owner's private database")
        server.createZone(change.zone.name, in: server.icloud.account(device: device))
        store.update { state in
          state.pendingZones.removeAll { $0 == change }
          state.zones.insert(change.zone)
        }
        saved.append(CKRecordZone(zoneID: change.zone.id))
      case .delete where !deleting.contains(change.zone):
        dispatch(.deleteZone(zone: change.zone.name), as: .deleteZone(change.zone))
      case .delete:
        continue
      }
    }

    return saved
  }

  /// Asks the delegate for batches until it has nothing it hasn't already handed over, then sends
  /// each zone's saves and deletes as a request of their own.
  private func sendRecordZoneChanges() async throws {
    var handedOver = lock.withLock { Set(outstanding.values.flatMap(\.changes)) }

    while let delegate {
      let excluded = handedOver
      let context = SendChangesContext(
        reason: .manual, options: .init(scope: .init(includes: { !excluded.contains($0) })))
      guard let batch = await delegate.nextRecordZoneChangeBatch(context, syncEngine: self) else {
        return
      }

      let saves = batch.recordsToSave.filter { !handedOver.contains(.saveRecord($0.recordID)) }
      let deletes = batch.recordIDsToDelete.filter { !handedOver.contains(.deleteRecord($0)) }
      let isNothingNew = saves.isEmpty && deletes.isEmpty
      if isNothingNew { return }

      handedOver.formUnion(saves.map { .saveRecord($0.recordID) })
      handedOver.formUnion(deletes.map { .deleteRecord($0) })
      try sendSaves(saves)
      sendDeletes(deletes)
    }
  }

  private func sendSaves(_ records: [CKRecord]) throws {
    for (zone, records) in Self.byZone(records, { Zone($0.recordID.zoneID) }) {
      let saves = try records.map { record in
        Save(
          name: record.recordID.recordName, fields: try RecordFields.encode(record),
          tag: RecordFields.tag(of: record))
      }
      dispatch(.save(zone: zone.name, records: saves), as: .save(zone: zone, records: records))
    }
  }

  private func sendDeletes(_ ids: [CKRecord.ID]) {
    for (zone, ids) in Self.byZone(ids, { Zone($0.zoneID) }) {
      dispatch(
        .delete(zone: zone.name, records: ids.map(\.recordName)), as: .delete(zone: zone, ids: ids))
    }
  }

  /// In zone order, since each zone's request draws from the seed as it's sent, and a dictionary's
  /// order changes from one process to the next, which would stop a seed replaying.
  private static func byZone<T>(
    _ items: [T], _ zone: (T) -> Zone
  ) -> [(zone: Zone, items: [T])] {
    Dictionary(grouping: items, by: zone).sorted { $0.key < $1.key }.map { ($0.key, $0.value) }
  }

  private func dispatch(_ request: Request, as kind: Outstanding) {
    let id =
      isShared
      ? server.icloud.sendShared(device: device, owner: kind.zone.owner, request: request)
      : server.icloud.send(device: device, request: request)
    lock.withLock { outstanding[id] = kind }
    server.run(until: id)
  }

  /// Reports every answer that has arrived for this device, database changes first as
  /// `CKSyncEngine` orders them. A send iCloud refused whole stays pending and is thrown.
  private func settle() async throws {
    let answers = lock.withLock {
      server.take(outstanding.keys).map { arrived in
        (outstanding.removeValue(forKey: arrived.request)!, arrived.answer)
      }
    }
    guard !answers.isEmpty else { return }

    var report = Report()
    for (kind, answer) in answers {
      try receive(answer, for: kind, into: &report)
    }

    for event in report.events {
      await emit(event)
    }
    await emit(.stateUpdate(.init(stateSerialization: store.serialization)))

    if let refused = report.refused {
      throw refused
    }
  }

  private func receive(_ answer: Answer, for kind: Outstanding, into report: inout Report) throws {
    switch (kind, answer) {
    case (.save(let zone, let records), .sent(let sent)):
      try receiveSaves(sent, zone: zone, records: records, into: &report)
    case (.delete(let zone, let ids), .sent(let sent)):
      receiveDeletes(sent, zone: zone, ids: ids, into: &report)
    case (.save, .failed(let code)), (.delete, .failed(let code)):
      report.refused = report.refused ?? Self.error(code)
    case (.fetch(let zone), .fetched(let changes)):
      try receiveFetched(changes, zone: zone, into: &report)
    case (.fetch(let zone), .zoneDeleted(_, let reason)):
      receiveZoneDeleted(zone, reason: reason, into: &report)
    case (.fetch(let zone), .failed(let code)):
      report.fetched.append((zone.id, nil, Self.error(code)))
    case (.deleteZone(let zone), .zoneDeleted):
      store.update { state in
        state.pendingZones.removeAll { $0 == .init(kind: .delete, zone: zone) }
        state.forget(zone)
      }
      report.deletedZones.append(zone.id)
    case (.deleteZone(let zone), .failed(let code)):
      store.update { $0.pendingZones.removeAll { $0 == .init(kind: .delete, zone: zone) } }
      report.failedZoneDeletes[zone.id] = Self.error(code)
    default:
      preconditionFailure("the simulated iCloud answered \(kind) with \(answer)")
    }
  }

  private func receiveSaves(
    _ sent: Sent, zone: Zone, records: [CKRecord], into report: inout Report
  ) throws {
    let byName = Dictionary(uniqueKeysWithValues: records.map { ($0.recordID.recordName, $0) })
    let zoneID = zone.id
    var failed: [SyncEngineEvent.SentRecordZoneChanges.FailedRecordSave] = []
    for failure in sent.failed {
      let id = CKRecord.ID(recordName: failure.name, zoneID: zoneID)
      var userInfo: [String: Any] = [CKRecordChangedErrorClientRecordKey: byName[failure.name]!]
      if let serverRecord = failure.serverRecord {
        userInfo[CKRecordChangedErrorServerRecordKey] = try RecordFields.decode(
          serverRecord.fields, id: id, tag: serverRecord.tag)
      }
      failed.append(.init(record: byName[failure.name]!, error: Self.error(failure.code, userInfo)))
    }

    // As iCloud answers a save, with a copy carrying the new tag, which the app's next save of the
    // record has to start from.
    let savedRecords = try sent.saved.map { saved in
      let id = CKRecord.ID(recordName: saved.name, zoneID: zoneID)
      return try RecordFields.decode(
        RecordFields.encode(byName[saved.name]!), id: id, tag: saved.tag)
    }

    store.update { state in
      for saved in savedRecords {
        state.records[zone, default: [:]][saved.recordID.recordName] = .init(
          type: saved.recordType)
      }
      for failure in sent.failed where failure.serverRecord != nil {
        state.records[zone, default: [:]][failure.name] = .init(
          type: byName[failure.name]!.recordType)
      }
      let names = Set(records.map(\.recordID.recordName))
      state.pendingRecords.removeAll {
        $0.kind == .save && $0.zone == zone && names.contains($0.name)
      }
    }

    report.savedRecords += savedRecords
    report.failedRecordSaves += failed
  }

  private func receiveDeletes(
    _ sent: Sent, zone: Zone, ids: [CKRecord.ID], into report: inout Report
  ) {
    let zoneID = zone.id

    store.update { state in
      for name in sent.deleted {
        state.records[zone]?[name] = nil
      }
      let names = Set(ids.map(\.recordName))
      state.pendingRecords.removeAll {
        $0.kind == .delete && $0.zone == zone && names.contains($0.name)
      }
    }

    report.deletedRecordIDs += sent.deleted.map { CKRecord.ID(recordName: $0, zoneID: zoneID) }
    for failure in sent.failedDeletes {
      report.failedRecordDeletes[CKRecord.ID(recordName: failure.name, zoneID: zoneID)] =
        Self.error(failure.code)
    }
  }

  private func receiveFetched(_ changes: Changes, zone: Zone, into report: inout Report) throws {
    let zoneID = zone.id
    let modified = try changes.records.map { record in
      (
        record,
        try RecordFields.decode(
          record.fields, id: CKRecord.ID(recordName: record.name, zoneID: zoneID), tag: record.tag)
      )
    }

    let (isNewZone, deletions) = store.update { state in
      let isNewZone = state.zones.insert(zone).inserted
      state.cursors[zone] = changes.cursor
      for (record, decoded) in modified {
        state.records[zone, default: [:]][record.name] = .init(type: decoded.recordType)
      }
      let deletions = changes.deleted.map { name in
        let known = state.records[zone]?.removeValue(forKey: name)
        return SyncEngineEvent.FetchedRecordZoneChanges.Deletion(
          recordID: CKRecord.ID(recordName: name, zoneID: zoneID), recordType: known?.type)
      }
      return (isNewZone, deletions)
    }

    if isNewZone {
      report.modifiedZones.append(zoneID)
    }
    report.fetched.append(
      (zoneID, .init(modifications: modified.map(\.1), deletions: deletions), nil))
  }

  /// Reported only for a zone this device held, as a database change fetch reports only zones it
  /// listed before.
  private func receiveZoneDeleted(_ zone: Zone, reason: ZoneDeletion, into report: inout Report) {
    let isHeld = store.update { state in
      let isHeld = state.zones.contains(zone)
      state.forget(zone)
      return isHeld
    }
    guard isHeld else { return }

    let reason: CKDatabase.DatabaseChange.Deletion.Reason =
      switch reason {
      case .sent, .deleted: .deleted
      case .purged: .purged
      case .encryptedDataReset: .encryptedDataReset
      }
    report.deletedZoneReasons.append(.init(zoneID: zone.id, reason: reason))
  }

  private func emit(_ event: SyncEngineEvent) async {
    await delegate?.handleEvent(event, syncEngine: self)
  }

  /// Every code lab-icloud answers with is a `CKError.Code`.
  private static func error(_ code: UInt16, _ userInfo: [String: Any] = [:]) -> CKError {
    guard let code = CKError.Code(rawValue: Int(code)) else {
      preconditionFailure("the simulated iCloud answered with \(code), which isn't a CKError code")
    }

    return CKError(code, userInfo: userInfo)
  }
}

/// What one settle found, gathered so it's reported in `CKSyncEngine`'s order.
private struct Report {
  var modifiedZones: [CKRecordZone.ID] = []
  var deletedZoneReasons: [SyncEngineEvent.FetchedDatabaseChanges.Deletion] = []
  var fetched: [(CKRecordZone.ID, SyncEngineEvent.FetchedRecordZoneChanges?, CKError?)] = []
  var deletedZones: [CKRecordZone.ID] = []
  var failedZoneDeletes: [CKRecordZone.ID: CKError] = [:]
  var savedRecords: [CKRecord] = []
  var failedRecordSaves: [SyncEngineEvent.SentRecordZoneChanges.FailedRecordSave] = []
  var deletedRecordIDs: [CKRecord.ID] = []
  var failedRecordDeletes: [CKRecord.ID: CKError] = [:]
  var refused: CKError?

  var events: [SyncEngineEvent] {
    var events: [SyncEngineEvent] = []

    let hasDatabaseChanges = !modifiedZones.isEmpty || !deletedZoneReasons.isEmpty
    if hasDatabaseChanges {
      events.append(
        .fetchedDatabaseChanges(.init(modifications: modifiedZones, deletions: deletedZoneReasons)))
    }

    for (zoneID, changes, error) in fetched {
      events.append(.willFetchRecordZoneChanges(zoneID: zoneID))
      if let changes, !changes.modifications.isEmpty || !changes.deletions.isEmpty {
        events.append(.fetchedRecordZoneChanges(changes))
      }
      events.append(.didFetchRecordZoneChanges(zoneID: zoneID, error: error))
    }

    let hasSentZones = !deletedZones.isEmpty || !failedZoneDeletes.isEmpty
    if hasSentZones {
      events.append(
        .sentDatabaseChanges(
          .init(
            savedZones: [], failedZoneSaves: [], deletedZoneIDs: deletedZones,
            failedZoneDeletes: failedZoneDeletes)))
    }

    let hasSentRecords =
      !savedRecords.isEmpty || !failedRecordSaves.isEmpty || !deletedRecordIDs.isEmpty
      || !failedRecordDeletes.isEmpty
    if hasSentRecords {
      events.append(
        .sentRecordZoneChanges(
          .init(
            savedRecords: savedRecords, failedRecordSaves: failedRecordSaves,
            deletedRecordIDs: deletedRecordIDs, failedRecordDeletes: failedRecordDeletes)))
    }

    return events
  }
}

extension SimulatedState {
  /// The zone went, and every record in it with it.
  fileprivate mutating func forget(_ zone: Zone) {
    zones.remove(zone)
    cursors[zone] = nil
    records[zone] = nil
  }
}

private typealias Zone = SimulatedState.Zone

extension SimulatedSyncEngine.Outstanding {
  var zone: Zone {
    switch self {
    case .save(let zone, _), .delete(let zone, _), .fetch(let zone), .deleteZone(let zone): zone
    }
  }

  var fetchedZone: Zone? {
    if case .fetch(let zone) = self { zone } else { nil }
  }

  var deletedZone: Zone? {
    if case .deleteZone(let zone) = self { zone } else { nil }
  }

  /// The pending changes this request carries.
  var changes: [CKSyncEngine.PendingRecordZoneChange] {
    switch self {
    case .save(_, let records): records.map { .saveRecord($0.recordID) }
    case .delete(_, let ids): ids.map { .deleteRecord($0) }
    case .fetch, .deleteZone: []
    }
  }
}
