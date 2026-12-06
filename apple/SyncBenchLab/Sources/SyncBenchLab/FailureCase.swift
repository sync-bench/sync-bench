/// The cheapest kind of run that catches a failure, as the site's /failures page tiers them.
public enum Tier: String, Sendable {
  /// The schema check, before a build ships.
  case `static`
  /// The simulated iCloud, many devices in one test process.
  case lab
  /// The simulated iCloud once it's held to the probe's recordings of real iCloud.
  case calibrated
  /// The real app on Simulators or devices, signed into test accounts.
  case live
}

public struct FailureGroup: Sendable {
  public let id: String
  public let name: String
  public let cases: [FailureCase]

  init(id: String, name: String, cases: [FailureCase]) {
    self.id = id
    self.name = name
    self.cases = cases.map { $0.inGroup(id) }
  }
}

/// One failure from the catalogue or the app's own, with what must hold once it's over. A case the
/// simulated iCloud can cause runs against an app's own sync code; the rest say why they can't yet.
public struct FailureCase: Sendable, CustomStringConvertible {
  /// Returns the run it made, so the app's own rules can check where it ended.
  typealias Body = @Sendable (_ app: any LabApp, _ seed: UInt64) async throws -> LabRun

  /// An app's own case: steps on its devices, then the checks of what must hold.
  public typealias Steps = @Sendable (_ run: LabRun) async throws -> Void

  enum Lab: Sendable {
    case runs(Body)
    case notYet(String)
  }

  public private(set) var group = ""
  public let name: String
  public let holds: String
  public let tier: Tier
  /// Needs iCloud itself to misbehave, which only an app whose sync engine can be swapped for the
  /// simulated one can see. SwiftData and Core Data sync inside Apple's framework, so an app on
  /// either gets every case but these, run on Simulators rather than here.
  public let engineOnly: Bool
  /// The rows of the app's own manual sync checklist this case does the work of.
  public private(set) var standsIn: [String] = []
  let lab: Lab

  static func runs(
    name: String, holds: String, tier: Tier, engineOnly: Bool = false, _ body: @escaping Body
  ) -> FailureCase {
    FailureCase(name: name, holds: holds, tier: tier, engineOnly: engineOnly, lab: .runs(body))
  }

  static func notYet(
    name: String, holds: String, tier: Tier, engineOnly: Bool = false, because reason: String
  ) -> FailureCase {
    FailureCase(name: name, holds: holds, tier: tier, engineOnly: engineOnly, lab: .notYet(reason))
  }

  public var isRunnable: Bool {
    if case .runs = lab { true } else { false }
  }

  /// Why the simulated iCloud can't run it, or nil when it can.
  public var whyNotRunnable: String? {
    if case .notYet(let reason) = lab { reason } else { nil }
  }

  /// Runs the case on `app`, throwing `CaseFailed` with what was seen and the command that replays
  /// it when what must hold doesn't. The same seed runs the same way every time, as long as the
  /// app's own sync code does the same with what it's handed.
  public func run(_ app: any LabApp, seed: UInt64) async throws {
    guard case .runs(let body) = lab else {
      throw CaseNotRunnable(name: name, reason: whyNotRunnable ?? "")
    }

    let broken: (holds: String, seen: CaseFailed)?
    do {
      broken = try await self.broken(body, app: app, seed: seed)
    } catch {
      LabResults.failed(self, seed: seed, holds: holds, seen: "the app threw \(error)")
      throw error
    }

    guard let broken else {
      LabResults.passed(self, seed: seed)
      return
    }

    LabResults.failed(self, seed: seed, holds: broken.holds, seen: broken.seen.seen)
    throw failure(of: broken.holds, seed: seed, seen: broken.seen)
  }

  /// What must hold that didn't, the case's own or one of the app's rules, and what was seen.
  private func broken(_ body: Body, app: any LabApp, seed: UInt64) async throws -> (
    holds: String, seen: CaseFailed
  )? {
    let run: LabRun
    do {
      run = try await body(app, seed)
    } catch let failed as CaseFailed {
      return (holds, failed)
    }

    for rule in app.rules {
      do {
        try await rule.check(run)
      } catch let failed as CaseFailed {
        return ("the app's rule \(rule.holds)", failed)
      }
    }

    return nil
  }

  private func failure(of holds: String, seed: UInt64, seen failed: CaseFailed) -> CaseFailed {
    CaseFailed(
      seen: "\(name), seed \(seed): \(holds) failed, since \(failed.seen). "
        + "Replay it: \(Replay.command(case: name, seed: seed))")
  }

  public var description: String { "\(group): \(name)" }

  fileprivate func inGroup(_ id: String) -> FailureCase {
    var grouped = self
    grouped.group = id
    return grouped
  }

  func standing(in rows: [String]) -> FailureCase {
    var standing = self
    standing.standsIn = rows
    return standing
  }
}

extension FailureCase {
  /// The app's own case, for what turns on its data model, like a parent deleted while a child is
  /// added. It runs on an iCloud with no faults, beside the catalogue's in the same test and with
  /// the same replay command, so its name must differ from every catalogue case's.
  public init(name: String, holds: String, _ steps: @escaping Steps) {
    self.init(
      name: name, holds: holds, tier: .lab, engineOnly: false,
      lab: .runs { app, seed in
        let run = LabRun(app: app, seed: seed, faults: .scheduled(faults: []), rateLimit: nil)
        try await steps(run)
        return run
      })
    group = "app"
  }
}

public struct CaseNotRunnable: Error, CustomStringConvertible {
  public let name: String
  public let reason: String

  public var description: String { "\(name) can't run in the simulated iCloud: \(reason)" }
}
