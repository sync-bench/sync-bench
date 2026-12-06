import Foundation

/// With `SYNC_BENCH_RESULTS` naming a file, each case run appends one JSON line to it, which is how
/// `sync-bench lab` reads a run's results rather than parsing `swift test`'s output. The CLI makes
/// the file before the run, so a file that can't be opened stops the run rather than losing results.
enum LabResults {
  static let variable = "SYNC_BENCH_RESULTS"

  /// Swift Testing runs a parameterized test's cases at once, so appends take turns.
  private static let lock = NSLock()

  private struct Line: Encodable {
    let `case`: String
    let group: String
    let seed: UInt64
    let passed: Bool
    let holds: String?
    let seen: String?
  }

  static func passed(_ failureCase: FailureCase, seed: UInt64) {
    append(
      Line(
        case: failureCase.name, group: failureCase.group, seed: seed, passed: true, holds: nil,
        seen: nil))
  }

  static func failed(_ failureCase: FailureCase, seed: UInt64, holds: String, seen: String) {
    append(
      Line(
        case: failureCase.name, group: failureCase.group, seed: seed, passed: false, holds: holds,
        seen: seen))
  }

  private static func append(_ line: Line) {
    guard let path = ProcessInfo.processInfo.environment[variable] else { return }

    let encoder = JSONEncoder()
    encoder.outputFormatting = .sortedKeys
    let json: Data
    do {
      json = try encoder.encode(line)
    } catch {
      preconditionFailure("A lab result for \(line.case) didn't encode as JSON: \(error)")
    }

    lock.lock()
    defer { lock.unlock() }

    guard let file = FileHandle(forWritingAtPath: path) else {
      preconditionFailure("\(variable) is \(path), which can't be opened to write results to")
    }
    defer { try? file.close() }

    do {
      try file.seekToEnd()
      try file.write(contentsOf: json + Data("\n".utf8))
    } catch {
      preconditionFailure("Couldn't append a lab result to \(path): \(error)")
    }
  }
}
