import Foundation

/// Runs one failing case on one seed again, from the command its failure prints: `SYNC_BENCH_CASE`
/// keeps only that case in `Catalogue.runnable`, and `SYNC_BENCH_SEED` makes `Catalogue.seeds` that
/// one seed. A misspelt value stops the run rather than passing with nothing run.
enum Replay {
  static let caseVariable = "SYNC_BENCH_CASE"
  static let seedVariable = "SYNC_BENCH_SEED"

  static var caseName: String? {
    ProcessInfo.processInfo.environment[caseVariable]
  }

  static var seed: UInt64? {
    guard let value = ProcessInfo.processInfo.environment[seedVariable] else { return nil }
    guard let seed = UInt64(value) else {
      preconditionFailure("\(seedVariable) is \(value), which isn't a seed: a whole number from 0")
    }

    return seed
  }

  /// `xcodebuild test` passes a variable to the tests only under the `TEST_RUNNER_` prefix.
  static func command(case name: String, seed: UInt64) -> String {
    let quoted = "'" + name.replacingOccurrences(of: "'", with: #"'\''"#) + "'"
    return "\(caseVariable)=\(quoted) \(seedVariable)=\(seed) swift test, or with xcodebuild test "
      + "each variable prefixed TEST_RUNNER_"
  }
}
