import Foundation
import LabFFI

/// One simulated iCloud shared by every simulated device in a test. The network answers whichever
/// request is due next, whoever sent it, so an answer for another device is kept here until that
/// device asks for it.
public final class SimulatedServer: @unchecked Sendable {
  public let icloud: SimulatedICloud
  /// Guards the properties below.
  private let lock = NSLock()
  /// By account.
  private var zones: [String: Set<String>] = [:]
  private var arrived: [UInt64: Answer] = [:]

  public init(icloud: SimulatedICloud) {
    self.icloud = icloud
  }

  /// Every zone any device in `account` has made, including ones since deleted, standing in for
  /// the database changes a device would fetch to learn of them.
  public func knownZones(in account: String) -> [String] {
    lock.withLock { zones[account, default: []].sorted() }
  }

  func createZone(_ zone: String, in account: String) {
    lock.withLock { _ = zones[account, default: []].insert(zone) }
    icloud.createZone(account: account, zone: zone)
  }

  /// Steps the network until `request` is answered or held, or nothing is left to step, keeping
  /// every answer that arrives on the way.
  func run(until request: UInt64) {
    lock.withLock {
      while arrived[request] == nil, let step = icloud.step() {
        switch step {
        case .answer(_, let id, let answer):
          arrived[id] = answer
        case .held(_, let id, _, _) where id == request:
          return
        case .held, .fault:
          continue
        }
      }
    }
  }

  /// Steps the network until nothing is left on it: every scheduled fault applied, every held send
  /// let go once its device is back, and every answer kept for its device. This is time passing
  /// with no device syncing, so a cut-off device reconnects here however far off its reconnect is.
  public func runUntilIdle() {
    lock.withLock {
      while let step = icloud.step() {
        if case .answer(_, let id, let answer) = step {
          arrived[id] = answer
        }
      }
    }
  }

  /// The answers that have arrived for `requests`, removed from what's kept, oldest request first.
  func take(_ requests: some Collection<UInt64>) -> [(request: UInt64, answer: Answer)] {
    lock.withLock {
      requests.sorted().compactMap { id in
        arrived.removeValue(forKey: id).map { (id, $0) }
      }
    }
  }
}
