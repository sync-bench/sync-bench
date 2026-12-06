import CloudKit
import Foundation
import SyncBenchLab
import Testing

private let zone = CKRecordZone.ID(zoneName: "Notes")

/// An app whose sync code follows Apple's guidance: a refused save is put back to send again,
/// onto iCloud's copy when iCloud's changed, and a deleted zone takes its records with it. Sharing
/// a note shares the notebook it's in, every note in the owner's zone.
private struct NotesApp: LabApp {
  /// An app that drops a save iCloud refused, the bug the catalogue has to catch.
  var dropsRefusedSaves = false
  /// An app that lets a read-only participant edit and leaves iCloud to refuse it.
  var ignoresReadOnly = false
  var rules = [
    LabRule(holds: "No note is empty") { run in
      let empty = await run.heldItems().joined().filter(\.value.isEmpty)
      if !empty.isEmpty {
        throw CaseFailed(seen: "these notes are empty: \(empty)")
      }
    }
  ]

  func install(server: SimulatedServer, device: UInt32) async throws -> any LabDevice {
    let notes = try Notes(
      server: server, device: device, saved: Notes.Saved(), dropsRefusedSaves: dropsRefusedSaves,
      ignoresReadOnly: ignoresReadOnly)
    notes.engine.state.add(pendingDatabaseChanges: [.saveZone(CKRecordZone(zoneID: zone))])
    return notes
  }
}

private final class Notes: LabDevice, SyncEngineDelegate, @unchecked Sendable {
  /// What the app keeps across a relaunch: its notes and each engine's last saved state.
  struct Saved {
    var records: [String: CKRecord] = [:]
    var privateState: SyncEngineStateSerialization?
    var sharedState: SyncEngineStateSerialization?
    var readOnlyOwners: Set<String> = []
  }

  struct ReadOnly: Error {}

  private let server: SimulatedServer
  private let device: UInt32
  private let dropsRefusedSaves: Bool
  private let ignoresReadOnly: Bool
  /// Guards the property below.
  private let lock = NSLock()
  private var saved: Saved
  private var privateEngine: SimulatedSyncEngine!
  private var shared: SimulatedSyncEngine!
  var engine: SimulatedSyncEngine { privateEngine }
  var sharedEngine: SimulatedSyncEngine? { shared }

  init(
    server: SimulatedServer, device: UInt32, saved: Saved, dropsRefusedSaves: Bool,
    ignoresReadOnly: Bool
  ) throws {
    self.server = server
    self.device = device
    self.saved = saved
    self.dropsRefusedSaves = dropsRefusedSaves
    self.ignoresReadOnly = ignoresReadOnly
    privateEngine = try SimulatedSyncEngine(
      server: server, device: device, stateSerialization: saved.privateState, delegate: self)
    shared = try SimulatedSyncEngine(
      server: server, device: device, database: .shared, stateSerialization: saved.sharedState,
      delegate: self)
  }

  /// A note shared with this account lives in its owner's zone, which only the shared engine
  /// reaches.
  private func engine(for id: CKRecord.ID) -> SimulatedSyncEngine {
    let isOwnersNote = id.zoneID.ownerName != CKCurrentUserDefaultName
    return isOwnersNote ? shared : privateEngine
  }

  private func id(of item: String) -> CKRecord.ID {
    lock.withLock { saved.records[item]?.recordID } ?? CKRecord.ID(recordName: item, zoneID: zone)
  }

  func write(_ value: String, to item: String) async throws {
    let id = id(of: item)
    let isReadOnly = lock.withLock { saved.readOnlyOwners.contains(id.zoneID.ownerName) }
    if isReadOnly {
      throw ReadOnly()
    }

    lock.withLock {
      let record = saved.records[item] ?? CKRecord(recordType: "Note", recordID: id)
      record["value"] = value
      saved.records[item] = record
    }
    engine(for: id).state.add(pendingRecordZoneChanges: [.saveRecord(id)])
  }

  func delete(_ item: String) async throws {
    let id = id(of: item)
    _ = lock.withLock { saved.records.removeValue(forKey: item) }
    engine(for: id).state.add(pendingRecordZoneChanges: [.deleteRecord(id)])
  }

  func items() async -> [LabItem] {
    lock.withLock {
      saved.records.map { LabItem(name: $0.key, value: $0.value["value"] as? String ?? "") }
    }
  }

  func relaunch() async throws -> any LabDevice {
    try Notes(
      server: server, device: device, saved: lock.withLock { saved },
      dropsRefusedSaves: dropsRefusedSaves, ignoresReadOnly: ignoresReadOnly)
  }

  func share(
    _ item: String, with account: String, permission: CKShare.ParticipantPermission
  ) async throws {
    try privateEngine.share(zone, with: account, permission: permission)
  }

  /// The share is already in the shared database, so accepting it is fetching it.
  func acceptShare(
    of item: String, from owner: String, permission: CKShare.ParticipantPermission
  ) async throws {
    let isReadOnly = permission == .readOnly && !ignoresReadOnly
    if isReadOnly {
      _ = lock.withLock { saved.readOnlyOwners.insert(owner) }
    }
    try await shared.fetchChanges()
  }

  func removeParticipant(_ account: String, from item: String) async throws {
    privateEngine.removeParticipant(account, from: zone)
  }

  func leave(_ item: String) async throws {
    let id = id(of: item)
    shared.state.add(pendingDatabaseChanges: [.deleteZone(id.zoneID)])
    try await shared.sendChanges()
  }

  func handleEvent(_ event: SyncEngineEvent, syncEngine: any SyncEngine) async {
    switch event {
    case .stateUpdate(let update):
      let isShared = syncEngine === shared
      lock.withLock {
        if isShared {
          saved.sharedState = update.stateSerialization
        } else {
          saved.privateState = update.stateSerialization
        }
      }
    case .fetchedRecordZoneChanges(let changes):
      lock.withLock {
        for record in changes.modifications {
          saved.records[record.recordID.recordName] = record
        }
        for deletion in changes.deletions {
          saved.records[deletion.recordID.recordName] = nil
        }
      }
    case .fetchedDatabaseChanges(let changes) where !changes.deletions.isEmpty:
      forget(zones: changes.deletions.map(\.zoneID))
    case .sentDatabaseChanges(let sent) where !sent.deletedZoneIDs.isEmpty:
      forget(zones: sent.deletedZoneIDs)
    case .sentRecordZoneChanges(let sent):
      putBack(sent.failedRecordSaves, on: syncEngine)
    default:
      break
    }
  }

  private func forget(zones: [CKRecordZone.ID]) {
    let gone = Set(zones)
    lock.withLock {
      saved.records = saved.records.filter { !gone.contains($0.value.recordID.zoneID) }
    }
  }

  private func putBack(
    _ failures: [SyncEngineEvent.SentRecordZoneChanges.FailedRecordSave], on engine: any SyncEngine
  ) {
    guard !dropsRefusedSaves else { return }

    for failure in failures {
      let id = failure.record.recordID
      if let serverRecord = failure.error.serverRecord {
        serverRecord["value"] = failure.record["value"]
        lock.withLock { saved.records[id.recordName] = serverRecord }
      }
      engine.state.add(pendingRecordZoneChanges: [.saveRecord(id)])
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
      self.lock.withLock { self.saved.records[id.recordName] }
    }
  }
}

private let notesCases = [
  FailureCase(
    name: "Many notes written on one device",
    holds: "Every device ends with every note"
  ) { run in
    let first = try await run.install()
    try await run.install()
    for index in 0..<10 {
      try await first.write("\(index)", to: "note \(index)")
    }
    try await run.settle()

    try await run.expectNames(Set((0..<10).map { "note \($0)" }))
    try await run.expectSameItems()
  }
]

private let notesChecklist = [
  "Edit one note on two devices",
  "Write ten notes on one device and see them on another",
  "Delete the app's data in iCloud settings",
]

private func notesRunnable() -> [FailureCase] {
  Catalogue.runnable(
    adding: notesCases,
    standingIn: [
      "Two devices edit the same field": ["Edit one note on two devices"],
      "One device deletes what another edits": ["Edit one note on two devices"],
      "Many notes written on one device": [
        "Write ten notes on one device and see them on another"
      ],
    ], sharing: true)
}

@Test(.disabled(if: ProcessInfo.processInfo.environment["SYNC_BENCH_CASE"] != nil))
func theChecklistSplitsIntoRowsTheRunCoversAndRowsStillManual() {
  let checklist = ManualChecklist(rows: notesChecklist, cases: notesRunnable())
  print(checklist)

  #expect(
    checklist.covered.map(\.row) == [
      "Edit one note on two devices", "Write ten notes on one device and see them on another",
    ])
  #expect(
    checklist.covered.map(\.cases) == [
      ["Two devices edit the same field", "One device deletes what another edits"],
      ["Many notes written on one device"],
    ])
  #expect(checklist.stillManual == ["Delete the app's data in iCloud settings"])
}

@Test(arguments: notesRunnable(), Catalogue.seeds(3))
func aCorrectAppHoldsUpUnderEveryRunnableCaseAndItsOwn(
  _ failure: FailureCase, seed: UInt64
) async throws {
  try await failure.run(NotesApp(), seed: seed)
}

@Test func anAppsOwnRuleFailsACatalogueCaseThatBreaksIt() async throws {
  let purged = try #require(Catalogue.cases.first { $0.name == "A zone deleted, purged or reset" })
  let keepsANote = LabRule(holds: "Every device keeps a note") { run in
    let isEmptied = await run.heldItems().contains { $0.isEmpty }
    if isEmptied {
      throw CaseFailed(seen: "a device holds no notes")
    }
  }

  let error = await #expect(throws: CaseFailed.self) {
    try await purged.run(NotesApp(rules: [keepsANote]), seed: 2)
  }

  #expect(error?.seen.contains("the app's rule Every device keeps a note failed") == true)
  #expect(error?.seen.contains("SYNC_BENCH_CASE='A zone deleted, purged or reset'") == true)
}
@Test func anAppThatDropsARefusedSaveFailsTheICloudFullCase() async throws {
  let full = try #require(Catalogue.cases.first { $0.name == "iCloud full" })

  await #expect(throws: CaseFailed.self) {
    try await full.run(NotesApp(dropsRefusedSaves: true), seed: 1)
  }
}

@Test func aFailurePrintsTheCommandThatReplaysIt() async throws {
  let full = try #require(Catalogue.cases.first { $0.name == "iCloud full" })

  let error = await #expect(throws: CaseFailed.self) {
    try await full.run(NotesApp(dropsRefusedSaves: true), seed: 4)
  }

  let replay = "SYNC_BENCH_CASE='iCloud full' SYNC_BENCH_SEED=4 swift test"
  #expect(error?.seen.contains(replay) == true)
}

@Test(.disabled(if: ProcessInfo.processInfo.environment["SYNC_BENCH_CASE"] != nil))
func theSharingCasesRunOnlyForAnAppThatShares() {
  let sharing = Catalogue.cases.filter { $0.group == "sharing" && $0.isRunnable }.map(\.name)

  #expect(sharing.count == 5)
  #expect(Set(Catalogue.runnable.map(\.name)).isDisjoint(with: sharing))
  #expect(Set(Catalogue.runnable(adding: [], sharing: true).map(\.name)).isSuperset(of: sharing))
}

@Test func anAppWhoseReadOnlyEditReachesICloudFailsTheReadOnlyCase() async throws {
  let readOnly = try #require(
    Catalogue.cases.first { $0.name == "Read-only participants try to write" })

  let error = await #expect(throws: CaseFailed.self) {
    try await readOnly.run(NotesApp(ignoresReadOnly: true), seed: 1)
  }

  #expect(error?.seen.contains("queued for iCloud to refuse") == true)
}

/// Keeps the simulated iCloud a run made, to read its clock once the run is over.
private final class Watched: LabApp, @unchecked Sendable {
  private let lock = NSLock()
  private var server: SimulatedServer?

  var endedAtMillis: UInt64? { lock.withLock { server?.icloud.nowMillis() } }

  func install(server: SimulatedServer, device: UInt32) async throws -> any LabDevice {
    lock.withLock { self.server = server }
    return try await NotesApp().install(server: server, device: device)
  }
}

@Test func aSeedReplaysTheSameHistoryAndAnotherDoesNot() async throws {
  let drops = try #require(
    Catalogue.cases.first { $0.name == "The network drops and returns, over and over" })

  func endedAt(seed: UInt64) async throws -> UInt64? {
    let app = Watched()
    try await drops.run(app, seed: seed)
    return app.endedAtMillis
  }

  let first = try await endedAt(seed: 7)
  #expect(first != nil)
  #expect(try await endedAt(seed: 7) == first)
  #expect(try await endedAt(seed: 8) != first)
}

@Test func aCaseTheSimulatedICloudCantCauseSaysWhy() async throws {
  let live = try #require(Catalogue.cases.first { $0.tier == .live })

  #expect(live.whyNotRunnable != nil)
  await #expect(throws: CaseNotRunnable.self) {
    try await live.run(NotesApp(), seed: 1)
  }
}
