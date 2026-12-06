import CloudKit
import LabFFI

/// One run of one case: the app, the simulated iCloud it runs on, and the devices installed so far.
public final class LabRun: @unchecked Sendable {
  public let server: SimulatedServer
  private let app: any LabApp
  /// Read and replaced only by the case's own task, one step at a time.
  public private(set) var devices: [any LabDevice] = []

  init(app: any LabApp, seed: UInt64, faults: Faults, rateLimit: RateLimit?) {
    self.app = app
    server = SimulatedServer(
      icloud: SimulatedICloud(options: Options(seed: seed, faults: faults, rateLimit: rateLimit)))
  }

  /// Installs the app on the next device, numbered from zero in the order installed.
  @discardableResult
  public func install() async throws -> any LabDevice {
    let device = try await app.install(server: server, device: UInt32(devices.count))
    devices.append(device)
    return device
  }

  /// Installs the app on the next device, signed in to `account` rather than the run's default.
  @discardableResult
  public func install(signedInTo account: String) async throws -> any LabDevice {
    _ = server.icloud.switchAccounts(device: UInt32(devices.count), account: account)
    return try await install()
  }

  /// Deletes the app from device `index` and installs it fresh in its place.
  public func reinstall(_ index: Int) async throws {
    devices[index] = try await app.install(server: server, device: UInt32(index))
  }

  public func relaunch(_ index: Int) async throws {
    devices[index] = try await devices[index].relaunch()
  }

  /// Time passes and every device syncs, a few times over, so a refused save the app put back is
  /// sent again and every device fetches the result. It's how long a case waits for quiet.
  public func settle() async throws {
    for _ in 0..<Self.settleRounds {
      server.runUntilIdle()
      for device in devices {
        try await send(device)
      }
      server.runUntilIdle()
      for device in devices {
        try await fetch(device)
      }
    }
  }

  /// Rounds enough for a conflict: refused, merged and saved again, then fetched by the others.
  private static let settleRounds = 4

  /// A send or fetch iCloud refused whole stays with the engine to try again, as `CKSyncEngine`
  /// keeps it, so a case carries on.
  private static func retried(_ sync: () async throws -> Void) async throws {
    do {
      try await sync()
    } catch is CKError {
      return
    }
  }

  public func send(_ device: any LabDevice) async throws {
    try await Self.retried { try await device.engine.sendChanges() }
    if let shared = device.sharedEngine {
      try await Self.retried { try await shared.sendChanges() }
    }
  }

  public func fetch(_ device: any LabDevice) async throws {
    try await Self.retried { try await device.engine.fetchChanges() }
    if let shared = device.sharedEngine {
      try await Self.retried { try await shared.fetchChanges() }
    }
  }

  public func expectSameItems() async throws {
    let held = await heldItems()
    let first = held[0]

    let isSame = held.allSatisfy { $0 == first }
    if !isSame {
      throw CaseFailed(seen: "the devices hold different items: \(Self.describe(held))")
    }
  }

  public func expectNoDuplicates() async throws {
    let held = await heldItems()

    for (index, items) in held.enumerated() {
      let names = items.map(\.name)
      let isDuplicated = Set(names).count != names.count
      if isDuplicated {
        throw CaseFailed(seen: "device \(index) holds an item twice: \(items)")
      }
    }
  }

  public func expectNames(_ expected: Set<String>) async throws {
    let held = await heldItems()

    let isExpected = held.allSatisfy { Set($0.map(\.name)) == expected }
    if !isExpected {
      throw CaseFailed(
        seen: "expected every device to hold \(expected.sorted()), "
          + "but they hold \(Self.describe(held))")
    }
  }

  public func expectHeld(_ expected: [LabItem]) async throws {
    let held = await heldItems()

    let isExpected = held.allSatisfy { $0 == expected.sorted() }
    if !isExpected {
      throw CaseFailed(
        seen: "expected every device to hold \(expected.sorted()), "
          + "but they hold \(Self.describe(held))")
    }
  }

  public func heldItems() async -> [[LabItem]] {
    var held: [[LabItem]] = []
    for device in devices {
      held.append(await device.items().sorted())
    }
    return held
  }

  private static func describe(_ held: [[LabItem]]) -> String {
    held.enumerated().map { "device \($0.offset) \($0.element)" }.joined(separator: ", ")
  }
}

/// What a case saw that breaks what must hold after it.
public struct CaseFailed: Error, CustomStringConvertible {
  public let seen: String

  public init(seen: String) {
    self.seen = seen
  }

  public var description: String { seen }
}
