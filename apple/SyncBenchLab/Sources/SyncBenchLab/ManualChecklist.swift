/// The app's manual sync checklist split into the rows a run's cases now do the work of and the
/// rows still checked by hand. A row counts as covered when a case in the run names it, so the
/// split holds for a run whose every case passed.
public struct ManualChecklist: Sendable, CustomStringConvertible {
  public struct Covered: Sendable {
    public let row: String
    public let cases: [String]
  }

  public let covered: [Covered]
  public let stillManual: [String]

  /// `rows` in the checklist's own order. A case naming a row the checklist doesn't have stops the
  /// run, since a misspelt row would otherwise read as still manual.
  public init(rows: [String], cases: [FailureCase]) {
    let unknown = Set(cases.flatMap(\.standsIn)).subtracting(rows)
    precondition(
      unknown.isEmpty, "A case stands in for \(unknown.sorted()), which the checklist doesn't have")

    var covered: [Covered] = []
    var stillManual: [String] = []
    for row in rows {
      let standing = cases.filter { $0.standsIn.contains(row) }.map(\.name)
      if standing.isEmpty {
        stillManual.append(row)
      } else {
        covered.append(Covered(row: row, cases: standing))
      }
    }

    self.covered = covered
    self.stillManual = stillManual
  }

  public var description: String {
    let coveredLines = covered.map { "  \($0.row), by \($0.cases.joined(separator: "; "))" }
    let manualLines = stillManual.map { "  \($0)" }

    let lines =
      ["Covered by the lab, \(covered.count):"] + coveredLines
      + ["Still manual, \(stillManual.count):"] + manualLines

    return lines.joined(separator: "\n")
  }
}
