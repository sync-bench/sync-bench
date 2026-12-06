import CloudKit
import Foundation
import LabFFI
import SyncBenchLab
import Testing

private let zone = CKRecordZone.ID(zoneName: "Probe")

/// An app's sync code in miniature: records held in memory, sent from the engine's pending changes,
/// and every event kept.
private final class Device: SyncEngineDelegate, @unchecked Sendable {
  private let lock = NSLock()
  private var heldRecords: [String: CKRecord] = [:]
  private var eventLog: [SyncEngineEvent] = []
  private(set) var engine: SimulatedSyncEngine!

  init(
    server: SimulatedServer, device: UInt32, database: CKDatabase.Scope = .private,
    state: SyncEngineStateSerialization? = nil
  ) throws {
    engine = try SimulatedSyncEngine(
      server: server, device: device, database: database, stateSerialization: state,
      delegate: self)
  }

  var records: [String: CKRecord] { lock.withLock { heldRecords } }
  var events: [SyncEngineEvent] { lock.withLock { eventLog } }

  func save(_ record: CKRecord) async throws {
    lock.withLock { heldRecords[record.recordID.recordName] = record }
    engine.state.add(pendingRecordZoneChanges: [.saveRecord(record.recordID)])
    try await engine.sendChanges()
  }

  func delete(_ name: String) async throws {
    lock.withLock { heldRecords[name] = nil }
    engine.state.add(pendingRecordZoneChanges: [
      .deleteRecord(CKRecord.ID(recordName: name, zoneID: zone))
    ])
    try await engine.sendChanges()
  }

  func handleEvent(_ event: SyncEngineEvent, syncEngine: any SyncEngine) async {
    lock.withLock {
      eventLog.append(event)
      switch event {
      case .fetchedRecordZoneChanges(let changes):
        for record in changes.modifications {
          heldRecords[record.recordID.recordName] = record
        }
        for deletion in changes.deletions {
          heldRecords[deletion.recordID.recordName] = nil
        }
      case .sentRecordZoneChanges(let sent):
        for record in sent.savedRecords {
          heldRecords[record.recordID.recordName] = record
        }
      case .fetchedDatabaseChanges(let changes) where !changes.deletions.isEmpty:
        heldRecords.removeAll()
      default:
        break
      }
    }
  }

  func nextRecordZoneChangeBatch(
    _ context: SendChangesContext, syncEngine: any SyncEngine
  ) async -> RecordZoneChangeBatch? {
    let pending = syncEngine.state.pendingRecordZoneChanges.filter {
      context.options.scope.contains($0)
    }
    guard !pending.isEmpty else { return nil }

    return await RecordZoneChangeBatch(pendingChanges: pending) { id in
      self.lock.withLock { self.heldRecords[id.recordName] }
    }
  }
}

private func makeServer(seed: UInt64 = 7) -> SimulatedServer {
  SimulatedServer(
    icloud: SimulatedICloud(
      options: Options(seed: seed, faults: .scheduled(faults: []), rateLimit: nil)))
}

private func counter(_ value: Int, label: String) -> CKRecord {
  let record = CKRecord(
    recordType: "Counter", recordID: CKRecord.ID(recordName: "counter", zoneID: zone))
  record.encryptedValues["counter"] = value
  record["label"] = label
  return record
}

private func makeZone(on device: Device) async throws {
  device.engine.state.add(pendingDatabaseChanges: [.saveZone(CKRecordZone(zoneID: zone))])
  try await device.engine.sendChanges()
}

@Test func aRecordSavedOnOneDeviceArrivesOnAnotherWithEveryField() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  let b = try Device(server: server, device: 1)
  try await makeZone(on: a)

  let record = counter(1, label: "first")
  let file = FileManager.default.temporaryDirectory.appending(path: "lab-test-\(UUID()).bin")
  try Data([1, 2, 3]).write(to: file)
  record["attachment"] = CKAsset(fileURL: file)
  try await a.save(record)
  try await b.engine.fetchChanges()

  #expect(a.engine.state.pendingRecordZoneChanges.isEmpty)
  let fetched = try #require(b.records["counter"])
  #expect(fetched.recordType == "Counter")
  #expect(fetched.encryptedValues["counter"] as? Int == 1)
  #expect(fetched["label"] as? String == "first")
  let asset = try #require(fetched["attachment"] as? CKAsset)
  #expect(try Data(contentsOf: try #require(asset.fileURL)) == Data([1, 2, 3]))
}

@Test func anEditOnAStaleCopyIsRefusedWithTheServersCopyAndLandsOnceMadeOnIt() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  let b = try Device(server: server, device: 1)
  try await makeZone(on: a)
  try await a.save(counter(1, label: "first"))
  try await b.engine.fetchChanges()

  let fromB = try #require(b.records["counter"])
  fromB["label"] = "from B"
  try await b.save(fromB)
  let fromA = try #require(a.records["counter"])
  fromA["label"] = "from A"
  try await a.save(fromA)

  let failure = try #require(firstFailedSave(on: a))
  #expect(failure.error.code == .serverRecordChanged)
  let serverRecord = try #require(failure.error.serverRecord)
  #expect(serverRecord["label"] as? String == "from B")
  #expect(a.engine.state.pendingRecordZoneChanges.isEmpty)

  serverRecord.encryptedValues["counter"] = 2
  try await a.save(serverRecord)
  try await b.engine.fetchChanges()

  #expect(b.records["counter"]?.encryptedValues["counter"] as? Int == 2)
  #expect(b.records["counter"]?["label"] as? String == "from B")
}

@Test func aFreshRecordSavedOverOneTheServerHoldsIsRefused() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  try await makeZone(on: a)
  try await a.save(counter(1, label: "first"))

  try await a.save(counter(2, label: "system fields dropped"))

  let failure = try #require(firstFailedSave(on: a))
  #expect(failure.error.code == .serverRecordChanged)
  #expect(failure.error.serverRecord?["label"] as? String == "first")
}

@Test func anEditStartedFromKeptSystemFieldsLands() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  let b = try Device(server: server, device: 1)
  try await makeZone(on: a)
  try await a.save(counter(1, label: "first"))

  let archiver = NSKeyedArchiver(requiringSecureCoding: true)
  try #require(a.records["counter"]).encodeSystemFields(with: archiver)
  archiver.finishEncoding()
  let unarchiver = try NSKeyedUnarchiver(forReadingFrom: archiver.encodedData)
  let edit = try #require(CKRecord(coder: unarchiver))
  edit["label"] = "second"
  try await a.save(edit)
  try await b.engine.fetchChanges()

  #expect(firstFailedSave(on: a) == nil)
  #expect(b.records["counter"]?["label"] as? String == "second")
}

private func firstFailedSave(on device: Device) -> SyncEngineEvent.SentRecordZoneChanges
  .FailedRecordSave?
{
  for case .sentRecordZoneChanges(let sent) in device.events {
    if let failed = sent.failedRecordSaves.first { return failed }
  }
  return nil
}

@Test func aDeletionArrivesWithTheRecordsType() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  let b = try Device(server: server, device: 1)
  try await makeZone(on: a)
  try await a.save(counter(1, label: "first"))
  try await b.engine.fetchChanges()

  try await a.delete("counter")
  try await b.engine.fetchChanges()

  #expect(b.records.isEmpty)
  let deletion = try #require(
    b.events.compactMap { event -> SyncEngineEvent.FetchedRecordZoneChanges.Deletion? in
      guard case .fetchedRecordZoneChanges(let changes) = event else { return nil }
      return changes.deletions.first
    }.first)
  #expect(deletion.recordType == "Counter")
}

@Test func aZoneDeletedOnOneDeviceIsFetchedAsDeletedOnAnother() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  let b = try Device(server: server, device: 1)
  try await makeZone(on: a)
  try await a.save(counter(1, label: "first"))
  try await b.engine.fetchChanges()

  a.engine.state.add(pendingDatabaseChanges: [.deleteZone(zone)])
  try await a.engine.sendChanges()
  try await b.engine.fetchChanges()

  #expect(a.engine.state.pendingDatabaseChanges.isEmpty)
  #expect(b.records.isEmpty)
  let reasons = b.events.flatMap { event -> [CKDatabase.DatabaseChange.Deletion.Reason] in
    guard case .fetchedDatabaseChanges(let changes) = event else { return [] }
    return changes.deletions.map(\.reason)
  }
  #expect(reasons == [.deleted])
}

@Test func aRestoredStateFetchesOnlyWhatChangedSince() async throws {
  let server = makeServer()
  let a = try Device(server: server, device: 0)
  let b = try Device(server: server, device: 1)
  try await makeZone(on: a)
  try await a.save(counter(1, label: "first"))
  try await b.engine.fetchChanges()

  let saved = try #require(
    b.events.compactMap { event -> SyncEngineStateSerialization? in
      guard case .stateUpdate(let update) = event else { return nil }
      return update.stateSerialization
    }.last)
  let state = try JSONDecoder().decode(
    SyncEngineStateSerialization.self, from: JSONEncoder().encode(saved))
  let relaunched = try Device(server: server, device: 1, state: state)
  try await relaunched.engine.fetchChanges()

  #expect(relaunched.records.isEmpty)
}

@Test func stateAnAppSavedFromAppleEngineStaysAppleEngineState() throws {
  let saved = try JSONDecoder().decode(
    CKSyncEngine.State.Serialization.self, from: Data(#"{"data":""}"#.utf8))
  let wrapped = SyncEngineStateSerialization(cloudKit: saved)
  let state = try JSONDecoder().decode(
    SyncEngineStateSerialization.self, from: JSONEncoder().encode(wrapped))

  #expect(throws: StateNotForThisEngine.self) {
    try Device(server: makeServer(), device: 0, state: state)
  }
}

/// An owner's device holding a counter in its own zone, shared with a participant's device in
/// another account, which syncs the shared database.
private func shared(_ permission: Permission) async throws -> (
  server: SimulatedServer, owner: Device, participant: Device
) {
  let server = makeServer()
  _ = server.icloud.switchAccounts(device: 0, account: "owner")
  _ = server.icloud.switchAccounts(device: 1, account: "friend")
  let owner = try Device(server: server, device: 0)
  let participant = try Device(server: server, device: 1, database: .shared)
  try await makeZone(on: owner)
  try await owner.save(counter(1, label: "first"))
  #expect(
    server.icloud.shareZone(
      owner: "owner", zone: zone.zoneName, participant: "friend", permission: permission))

  return (server, owner, participant)
}

@Test func aParticipantFetchesASharedZoneUnderItsOwnerAndItsEditsReachTheOwner() async throws {
  let (_, owner, participant) = try await shared(.readWrite)

  try await participant.engine.fetchChanges()
  let fetched = try #require(participant.records["counter"])
  fetched["label"] = "from the participant"
  try await participant.save(fetched)
  try await owner.engine.fetchChanges()

  #expect(fetched.recordID.zoneID == CKRecordZone.ID(zoneName: zone.zoneName, ownerName: "owner"))
  #expect(firstFailedSave(on: participant) == nil)
  #expect(owner.records["counter"]?["label"] as? String == "from the participant")
}

@Test func aReadOnlyParticipantsSaveIsRefused() async throws {
  let (_, _, participant) = try await shared(.readOnly)

  try await participant.engine.fetchChanges()
  let fetched = try #require(participant.records["counter"])
  fetched["label"] = "from the participant"
  try await participant.save(fetched)

  #expect(firstFailedSave(on: participant)?.error.code == .permissionFailure)
}

@Test func aParticipantWhoseAccessIsRemovedFetchesTheZoneAsDeleted() async throws {
  let (server, _, participant) = try await shared(.readWrite)
  try await participant.engine.fetchChanges()

  #expect(
    server.icloud.removeParticipant(owner: "owner", zone: zone.zoneName, participant: "friend"))
  try await participant.engine.fetchChanges()

  #expect(participant.records.isEmpty)
  let deleted = participant.events.flatMap { event -> [CKRecordZone.ID] in
    guard case .fetchedDatabaseChanges(let changes) = event else { return [] }
    return changes.deletions.map(\.zoneID)
  }
  #expect(deleted == [CKRecordZone.ID(zoneName: zone.zoneName, ownerName: "owner")])
}

@Test func aDeviceInAnotherAccountFetchesNoneOfTheFirstAccountsZones() async throws {
  let (server, _, _) = try await shared(.readWrite)
  _ = server.icloud.switchAccounts(device: 2, account: "stranger")
  let stranger = try Device(server: server, device: 2)

  try await stranger.engine.fetchChanges()

  let fetchedZones = stranger.events.filter { event in
    if case .willFetchRecordZoneChanges = event { true } else { false }
  }
  #expect(fetchedZones.isEmpty)
}
