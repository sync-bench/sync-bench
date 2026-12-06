import CloudKit

/// The app's engine: every call goes to Apple's `CKSyncEngine`, and every event comes back as a
/// `SyncEngineEvent`.
public final class CloudKitSyncEngine: SyncEngine {
  public let state: any SyncEngineState
  private let bridge: Bridge
  private let engine: CKSyncEngine

  public init(
    database: CKDatabase, stateSerialization: SyncEngineStateSerialization?,
    delegate: any SyncEngineDelegate
  ) throws {
    var restored: CKSyncEngine.State.Serialization?
    switch stateSerialization?.storage {
    case .cloudKit(let serialization): restored = serialization
    case .simulated: throw StateNotForThisEngine()
    case nil: restored = nil
    }

    bridge = Bridge(delegate: delegate)
    engine = CKSyncEngine(
      CKSyncEngine.Configuration(
        database: database, stateSerialization: restored, delegate: bridge))
    state = CloudKitState(engine.state)
    bridge.engine = self
  }

  public func fetchChanges() async throws {
    try await engine.fetchChanges()
  }

  public func sendChanges() async throws {
    try await engine.sendChanges()
  }
}

final class CloudKitState: SyncEngineState, @unchecked Sendable {
  private let state: CKSyncEngine.State

  init(_ state: CKSyncEngine.State) {
    self.state = state
  }

  var pendingRecordZoneChanges: [CKSyncEngine.PendingRecordZoneChange] {
    state.pendingRecordZoneChanges
  }

  var pendingDatabaseChanges: [CKSyncEngine.PendingDatabaseChange] {
    state.pendingDatabaseChanges
  }

  func add(pendingRecordZoneChanges changes: [CKSyncEngine.PendingRecordZoneChange]) {
    state.add(pendingRecordZoneChanges: changes)
  }

  func remove(pendingRecordZoneChanges changes: [CKSyncEngine.PendingRecordZoneChange]) {
    state.remove(pendingRecordZoneChanges: changes)
  }

  func add(pendingDatabaseChanges changes: [CKSyncEngine.PendingDatabaseChange]) {
    state.add(pendingDatabaseChanges: changes)
  }

  func remove(pendingDatabaseChanges changes: [CKSyncEngine.PendingDatabaseChange]) {
    state.remove(pendingDatabaseChanges: changes)
  }
}

/// `CKSyncEngine`'s delegate, passing each call on to the app's in this package's types.
private final class Bridge: CKSyncEngineDelegate, @unchecked Sendable {
  weak var delegate: (any SyncEngineDelegate)?
  /// Set once the engine exists, since the engine's configuration takes the bridge first.
  weak var engine: CloudKitSyncEngine?

  init(delegate: any SyncEngineDelegate) {
    self.delegate = delegate
  }

  func handleEvent(_ event: CKSyncEngine.Event, syncEngine: CKSyncEngine) async {
    guard let delegate, let engine, let event = SyncEngineEvent(event) else { return }

    await delegate.handleEvent(event, syncEngine: engine)
  }

  func nextRecordZoneChangeBatch(
    _ context: CKSyncEngine.SendChangesContext, syncEngine: CKSyncEngine
  ) async -> CKSyncEngine.RecordZoneChangeBatch? {
    guard let delegate, let engine else { return nil }

    let scope = context.options.scope
    let ours = SendChangesContext(
      reason: context.reason,
      options: .init(scope: .init(includes: { scope.contains($0) })))
    guard let batch = await delegate.nextRecordZoneChangeBatch(ours, syncEngine: engine) else {
      return nil
    }

    return CKSyncEngine.RecordZoneChangeBatch(
      recordsToSave: batch.recordsToSave, recordIDsToDelete: batch.recordIDsToDelete,
      atomicByZone: batch.atomicByZone)
  }
}

extension SyncEngineEvent {
  /// Nil for a case a later SDK adds, which this package doesn't know yet.
  init?(_ event: CKSyncEngine.Event) {
    switch event {
    case .stateUpdate(let update):
      self = .stateUpdate(
        StateUpdate(stateSerialization: .init(storage: .cloudKit(update.stateSerialization))))
    case .accountChange(let change):
      guard let changeType = AccountChange.ChangeType(change.changeType) else { return nil }
      self = .accountChange(AccountChange(changeType: changeType))
    case .fetchedDatabaseChanges(let changes):
      self = .fetchedDatabaseChanges(
        FetchedDatabaseChanges(
          modifications: changes.modifications.map(\.zoneID),
          deletions: changes.deletions.map { .init(zoneID: $0.zoneID, reason: $0.reason) }))
    case .fetchedRecordZoneChanges(let changes):
      self = .fetchedRecordZoneChanges(
        FetchedRecordZoneChanges(
          modifications: changes.modifications.map(\.record),
          deletions: changes.deletions.map {
            .init(recordID: $0.recordID, recordType: $0.recordType)
          }))
    case .sentDatabaseChanges(let sent):
      self = .sentDatabaseChanges(
        SentDatabaseChanges(
          savedZones: sent.savedZones,
          failedZoneSaves: sent.failedZoneSaves.map { .init(zone: $0.zone, error: $0.error) },
          deletedZoneIDs: sent.deletedZoneIDs,
          failedZoneDeletes: sent.failedZoneDeletes))
    case .sentRecordZoneChanges(let sent):
      self = .sentRecordZoneChanges(
        SentRecordZoneChanges(
          savedRecords: sent.savedRecords,
          failedRecordSaves: sent.failedRecordSaves.map {
            .init(record: $0.record, error: $0.error)
          },
          deletedRecordIDs: sent.deletedRecordIDs,
          failedRecordDeletes: sent.failedRecordDeletes))
    case .willFetchChanges: self = .willFetchChanges
    case .willFetchRecordZoneChanges(let fetch):
      self = .willFetchRecordZoneChanges(zoneID: fetch.zoneID)
    case .didFetchRecordZoneChanges(let fetch):
      self = .didFetchRecordZoneChanges(zoneID: fetch.zoneID, error: fetch.error)
    case .didFetchChanges: self = .didFetchChanges
    case .willSendChanges: self = .willSendChanges
    case .didSendChanges: self = .didSendChanges
    @unknown default: return nil
    }
  }
}

extension SyncEngineEvent.AccountChange.ChangeType {
  init?(_ changeType: CKSyncEngine.Event.AccountChange.ChangeType) {
    switch changeType {
    case .signIn: self = .signIn
    case .signOut: self = .signOut
    case .switchAccounts: self = .switchAccounts
    @unknown default: return nil
    }
  }
}
