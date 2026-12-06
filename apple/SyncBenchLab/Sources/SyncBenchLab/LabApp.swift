import CloudKit
import Foundation

/// What a catalogue case needs from an app: its own sync code installed on a simulated device. A
/// case names items and gives them values; the app decides what record each becomes, as it would
/// for a person typing into it.
public protocol LabApp: Sendable {
  /// A fresh install on `device`: no data and no saved engine state. The app makes its zone the
  /// way it does on a first launch.
  func install(server: SimulatedServer, device: UInt32) async throws -> any LabDevice
  /// What must hold for this app at the end of every case it runs, the catalogue's and its own.
  var rules: [LabRule] { get }
}

extension LabApp {
  public var rules: [LabRule] { [] }
}

/// Something the app's data must always satisfy once a case is over, like every task belonging to
/// a list that exists. A rule that doesn't hold throws `CaseFailed` saying what it saw.
public struct LabRule: Sendable {
  public typealias Check = @Sendable (_ run: LabRun) async throws -> Void

  public let holds: String
  let check: Check

  public init(holds: String, _ check: @escaping Check) {
    self.holds = holds
    self.check = check
  }
}

/// One device running the app. A case syncs it by calling its engine, which never syncs alone.
public protocol LabDevice: AnyObject, Sendable {
  var engine: SimulatedSyncEngine { get }
  /// Sets `item` to `value` and queues the change, as an edit in the app's own screen would.
  func write(_ value: String, to item: String) async throws
  func delete(_ item: String) async throws
  /// Everything the device holds, one entry per record the app has, duplicates included.
  func items() async -> [LabItem]
  /// The app quits and opens again, keeping what it saved to its own store and the engine state
  /// it last saved.
  func relaunch() async throws -> any LabDevice

  /// The engine on the shared database, for an app that syncs what other accounts share with it.
  var sharedEngine: SimulatedSyncEngine? { get }
  /// Shares `item` with `account`, as the person would from the app's share button. The app
  /// decides how much goes with it, since the simulated iCloud shares a whole zone.
  func share(
    _ item: String, with account: String, permission: CKShare.ParticipantPermission
  ) async throws
  /// What the app does once a person accepts the share of `item` that `owner` sent them, with the
  /// permission `CKShare.Metadata` would carry. An app refuses an edit to a read-only share itself,
  /// before iCloud has to.
  func acceptShare(
    of item: String, from owner: String, permission: CKShare.ParticipantPermission
  ) async throws
  func removeParticipant(_ account: String, from item: String) async throws
  /// Leaves `item`, shared with this device's account, keeping the owner's copy whole.
  func leave(_ item: String) async throws
}

/// An app that doesn't share leaves the sharing steps out, and a case that takes one throws this.
extension LabDevice {
  public var sharedEngine: SimulatedSyncEngine? { nil }

  public func share(
    _ item: String, with account: String, permission: CKShare.ParticipantPermission
  ) async throws {
    throw AppDoesNotShare()
  }

  public func acceptShare(
    of item: String, from owner: String, permission: CKShare.ParticipantPermission
  ) async throws {
    throw AppDoesNotShare()
  }

  public func removeParticipant(_ account: String, from item: String) async throws {
    throw AppDoesNotShare()
  }

  public func leave(_ item: String) async throws {
    throw AppDoesNotShare()
  }
}

public struct AppDoesNotShare: Error, CustomStringConvertible {
  public var description: String {
    "the app doesn't share, so it has no sharing steps; "
      + "leave out Catalogue.runnable(sharing: true), or give its devices the sharing steps"
  }
}

public struct LabItem: Hashable, Comparable, Sendable, CustomStringConvertible {
  public let name: String
  public let value: String

  public init(name: String, value: String) {
    self.name = name
    self.value = value
  }

  public static func < (lhs: LabItem, rhs: LabItem) -> Bool {
    (lhs.name, lhs.value) < (rhs.name, rhs.value)
  }

  public var description: String { "\(name)=\(value)" }
}
