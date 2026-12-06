import CloudKit
import LabFFI

/// The catalogue's runnable cases. Each causes its failure on the simulated iCloud, lets every
/// device settle, and checks what must hold.
enum Cases {
  static func devicesEditingAtOnce(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let deviceCount = 2 + Int(seed % 7)
    for _ in 0..<deviceCount {
      try await run.install()
    }

    for (index, device) in run.devices.enumerated() {
      try await device.write("from device \(index)", to: "shared")
      try await device.write("\(index)", to: "device \(index)")
    }
    try await run.settle()

    let own = (0..<deviceCount).map { "device \($0)" }
    try await run.expectNames(Set(own + ["shared"]))
    try await run.expectSameItems()
    return run
  }

  static func offlineForAWeek(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let week: UInt64 = 7 * 24 * 60 * 60 * 1000
    let run = LabRun(
      app: app, seed: seed,
      faults: .scheduled(faults: [
        ScheduledFault(atMillis: 0, fault: .cutOff(device: 1)),
        ScheduledFault(atMillis: week, fault: .reconnect(device: 1)),
      ]), rateLimit: nil)
    let online = try await run.install()
    let offline = try await run.install()

    // The online device's send steps the network past the cut-off, so the other's goes nowhere.
    try await online.write("sent", to: "online")
    try await run.send(online)
    try await offline.write("held", to: "offline")
    try await run.send(offline)
    try await run.fetch(offline)
    try await run.settle()

    try await run.expectNames(["online", "offline"])
    try await run.expectSameItems()
    return run
  }

  static func newDeviceJoins(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    for index in 0..<20 {
      try await first.write("\(index)", to: "item \(index)")
    }
    try await run.send(first)
    for index in 0..<5 {
      try await first.delete("item \(index)")
    }
    try await run.settle()

    try await run.install()
    try await run.settle()

    try await run.expectNames(Set((5..<20).map { "item \($0)" }))
    try await run.expectSameItems()
    return run
  }

  static func reinstalled(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("1", to: "from first")
    try await second.write("2", to: "from second")
    try await run.settle()

    try await run.reinstall(1)
    try await run.settle()

    try await run.expectNames(["from first", "from second"])
    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    return run
  }

  static func sameField(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("original", to: "title")
    try await run.settle()

    try await first.write("from first", to: "title")
    try await second.write("from second", to: "title")
    try await run.settle()

    try await run.expectSameItems()
    let value = await first.items().first { $0.name == "title" }?.value
    let isEitherEdit = value == "from first" || value == "from second"
    if !isEitherEdit {
      throw CaseFailed(seen: "the title ended as \(value ?? "nothing"), neither device's edit")
    }

    return run
  }

  static func deleteAgainstEdit(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("original", to: "note")
    try await run.settle()

    try await first.delete("note")
    try await second.write("edited", to: "note")
    try await run.settle()
    try await run.expectSameItems()
    let decided = await run.heldItems()

    try await run.settle()
    let later = await run.heldItems()
    let isStillDecided = later == decided
    if !isStillDecided {
      throw CaseFailed(seen: "the devices held \(decided), then \(later) a sync later")
    }

    return run
  }

  static func createdTwice(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("from first", to: "settings")
    try await second.write("from second", to: "settings")
    try await run.settle()

    try await run.expectNoDuplicates()
    try await run.expectNames(["settings"])
    try await run.expectSameItems()
    return run
  }

  static func staleCopy(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("original", to: "note")
    try await run.settle()

    try await second.write("from second", to: "note")
    try await run.send(second)
    try await first.write("from first", to: "note")
    try await run.send(first)
    try await run.settle()

    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    let isSent = first.engine.state.pendingRecordZoneChanges.isEmpty
    if !isSent {
      throw CaseFailed(seen: "the device whose copy was stale still has changes it never sent")
    }

    return run
  }

  static func dataBeforeSignIn(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let signedOut = try await run.install()
    let signedIn = try await run.install()
    await signedOut.engine.signOut()

    for index in 0..<3 {
      try await signedOut.write("\(index)", to: "made signed out \(index)")
    }
    try await run.send(signedOut)
    try await signedIn.write("1", to: "made signed in")
    try await run.settle()

    await signedOut.engine.signIn()
    try await run.settle()

    try await run.expectNames([
      "made signed out 0", "made signed out 1", "made signed out 2", "made signed in",
    ])
    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    return run
  }

  static func firstDevices(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("1", to: "from first")
    try await second.write("2", to: "from second")
    try await run.settle()

    try await run.expectNames(["from first", "from second"])
    try await run.expectSameItems()
    let isZoneMade = run.devices.allSatisfy { $0.engine.state.pendingDatabaseChanges.isEmpty }
    if !isZoneMade {
      throw CaseFailed(seen: "a device still has its zone waiting to be made")
    }

    return run
  }

  static func iCloudFull(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    try await run.install()
    run.server.icloud.limitStorage(bytes: 0)
    try await first.write("refused while full", to: "note")
    try await run.send(first)

    run.server.icloud.limitStorage(bytes: .max)
    try await run.settle()

    try await run.expectNames(["note"])
    try await run.expectSameItems()
    return run
  }

  static func rateLimited(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(
      app: app, seed: seed, faults: .scheduled(faults: []),
      rateLimit: RateLimit(requests: 2, perMillis: 1_000, waitMillis: 30_000))
    let first = try await run.install()
    try await run.install()
    for index in 0..<10 {
      try await first.write("\(index)", to: "item \(index)")
      try await run.send(first)
    }
    try await run.settle()

    try await run.expectNames(Set((0..<10).map { "item \($0)" }))
    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    return run
  }

  static func batchPartlyFails(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(
      app: app, seed: seed,
      faults: .scheduled(faults: [ScheduledFault(atMillis: 0, fault: .failRecord(device: 0))]),
      rateLimit: nil)
    let first = try await run.install()
    try await run.install()
    for index in 0..<4 {
      try await first.write("\(index)", to: "item \(index)")
    }
    try await run.settle()

    try await run.expectNames(Set((0..<4).map { "item \($0)" }))
    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    return run
  }

  static func networkDrops(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(
      app: app, seed: seed, faults: .drawn(devices: 2, untilMillis: 60_000), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    for index in 0..<5 {
      try await first.write("\(index)", to: "first \(index)")
      try await second.write("\(index)", to: "second \(index)")
      for device in run.devices {
        try await run.send(device)
        try await run.fetch(device)
      }
    }
    try await run.settle()

    let names = (0..<5).flatMap { ["first \($0)", "second \($0)"] }
    try await run.expectNames(Set(names))
    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    return run
  }

  static func iCloudUnavailable(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(
      app: app, seed: seed,
      faults: .scheduled(faults: [ScheduledFault(atMillis: 0, fault: .failRequest(device: 0))]),
      rateLimit: nil)
    let first = try await run.install()
    try await run.install()
    try await first.write("refused while unavailable", to: "note")
    try await run.send(first)
    try await run.settle()

    try await run.expectNames(["note"])
    try await run.expectSameItems()
    return run
  }

  static func killedMidSend(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(
      app: app, seed: seed,
      faults: .scheduled(faults: [
        ScheduledFault(atMillis: 0, fault: .cutOff(device: 0)),
        ScheduledFault(atMillis: 60_000, fault: .reconnect(device: 0)),
      ]), rateLimit: nil)
    let killed = try await run.install()
    let other = try await run.install()

    // The other device's send steps the network past the cut-off, so the killed one's is held.
    try await other.write("1", to: "from other")
    try await run.send(other)
    try await killed.write("2", to: "in flight")
    try await run.send(killed)
    try await run.relaunch(0)
    try await run.settle()

    try await run.expectNames(["from other", "in flight"])
    try await run.expectNoDuplicates()
    try await run.expectSameItems()
    return run
  }

  static func replaysDeletes(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    for index in 0..<100 {
      try await first.write("\(index)", to: "item \(index)")
    }
    try await run.send(first)
    for index in 0..<90 {
      try await first.delete("item \(index)")
    }
    try await run.settle()

    try await run.install()
    try await run.settle()

    try await run.expectNames(Set((90..<100).map { "item \($0)" }))
    try await run.expectSameItems()
    return run
  }

  static func ownerAndParticipantEdit(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let (owner, participant) = try await shared(
      ["title": "draft", "body": "draft"], on: run, permission: .readWrite)

    try await owner.write("from the owner", to: "title")
    try await participant.write("from the participant", to: "body")
    try await run.settle()

    try await run.expectSameItems()
    try await run.expectHeld([
      LabItem(name: "body", value: "from the participant"),
      LabItem(name: "title", value: "from the owner"),
    ])
    return run
  }

  static func accessRemovedMidEdit(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let (owner, participant) = try await shared(
      ["note": "from the owner"], on: run, permission: .readWrite)

    try await participant.write("mid-edit", to: "note")
    try await owner.removeParticipant(Self.participant, from: "note")
    try await run.settle()

    try await expectOnlyOwner(holds: [LabItem(name: "note", value: "from the owner")], in: run)
    return run
  }

  static func participantLeaves(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let (_, participant) = try await shared(
      ["note": "from the owner"], on: run, permission: .readWrite)
    try await participant.write("from the participant", to: "note")
    try await run.settle()

    try await participant.leave("note")
    try await run.settle()

    try await expectOnlyOwner(
      holds: [LabItem(name: "note", value: "from the participant")], in: run)
    return run
  }

  static func readOnlyWrite(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let (_, participant) = try await shared(
      ["note": "from the owner"], on: run, permission: .readOnly)

    // An app may refuse by throwing or by leaving the edit out; either is refusing on the device.
    try? await participant.write("from the participant", to: "note")
    let isQueued = participant.sharedEngine?.state.pendingRecordZoneChanges.isEmpty == false
    if isQueued {
      throw CaseFailed(seen: "the read-only participant's write was queued for iCloud to refuse")
    }

    try await run.settle()
    try await run.expectSameItems()
    try await run.expectHeld([LabItem(name: "note", value: "from the owner")])
    return run
  }

  static func ownerDeletes(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let (owner, _) = try await shared(["note": "from the owner"], on: run, permission: .readWrite)

    try await owner.delete("note")
    try await run.settle()
    try await run.expectNames([])

    try await run.relaunch(1)
    try await run.settle()
    try await run.expectNames([])
    return run
  }

  private static let participant = "participant"

  private static func expectOnlyOwner(holds expected: [LabItem], in run: LabRun) async throws {
    let held = await run.heldItems()

    let isOwnersAlone = held == [expected.sorted(), []]
    if !isOwnersAlone {
      throw CaseFailed(seen: "the owner and the participant hold \(held)")
    }
  }

  /// Installs an owner and a participant in two accounts, then the owner writes `items`, shares
  /// them, and the participant accepts, so both hold them.
  private static func shared(
    _ items: [String: String], on run: LabRun, permission: CKShare.ParticipantPermission
  ) async throws -> (owner: any LabDevice, participant: any LabDevice) {
    let owner = try await run.install(signedInTo: "owner")
    let participant = try await run.install(signedInTo: Self.participant)
    for (item, value) in items.sorted(by: <) {
      try await owner.write(value, to: item)
    }
    try await run.settle()

    for item in items.keys.sorted() {
      try await owner.share(item, with: Self.participant, permission: permission)
      try await participant.acceptShare(of: item, from: "owner", permission: permission)
    }
    try await run.settle()

    let all = items.map { LabItem(name: $0.key, value: $0.value) }
    try await run.expectHeld(all)
    return (owner, participant)
  }

  static func zonePurged(_ app: any LabApp, seed: UInt64) async throws -> LabRun {
    let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
    let first = try await run.install()
    let second = try await run.install()
    try await first.write("1", to: "from first")
    try await second.write("2", to: "from second")
    try await run.settle()

    let account = defaultAccount()
    for zone in run.server.knownZones(in: account) {
      _ = run.server.icloud.deleteZoneByUser(account: account, zone: zone)
    }
    try await run.settle()

    try await run.expectNames([])
    return run
  }
}
