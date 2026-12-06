/// Every failure the site's /failures page lists, in its groups and order, each with what must hold
/// once it's over. `scripts/check-catalogue.mjs` fails the gate when the two drift apart.
public enum Catalogue {
  public static let groups: [FailureGroup] = [
    FailureGroup(
      id: "devices", name: "Many devices",
      cases: [
        .runs(
          name: "Two to eight devices editing at once",
          holds: "Every device ends with the same data", tier: .lab, Cases.devicesEditingAtOnce),
        .notYet(
          name: "iPhone, iPad, Mac, Watch and Vision Pro together",
          holds: "Each platform's quirks, like background limits, still converge", tier: .live,
          because: Why.live),
        .runs(
          name: "A device offline for a week, then back",
          holds: "It catches up, and sends what it held", tier: .lab, Cases.offlineForAWeek),
        .runs(
          name: "A brand-new device joining an old account",
          holds: "It downloads everything, and the time it takes is measured", tier: .lab,
          Cases.newDeviceJoins),
        .notYet(
          name: "Clocks that disagree by minutes",
          holds: "The order of edits comes from sync, not from a wrong clock", tier: .lab,
          because: Why.noDeviceClocks),
        .runs(
          name: "The app deleted and reinstalled",
          holds: "Everything comes back from iCloud, and nothing is uploaded twice", tier: .lab,
          Cases.reinstalled),
        .notYet(
          name: "A device restored from an old backup",
          holds:
            "Its stale copy and change token are noticed, and it refetches instead of "
            + "overwriting newer data",
          tier: .lab, because: Why.noBackups),
        .notYet(
          name: "A device that hasn't opened the app in months",
          holds: "It catches up in full, and its old pending changes don't win over newer ones",
          tier: .lab, because: Why.noDeviceClocks),
      ]),
    FailureGroup(
      id: "conflicts", name: "Conflicts",
      cases: [
        .notYet(
          name: "Two devices edit the same record",
          holds: "Both edits merge, field by field, and neither is silently lost", tier: .lab,
          because: Why.appModel),
        .runs(
          name: "Two devices edit the same field",
          holds: "One rule decides the winner, the same way on every device", tier: .lab,
          Cases.sameField),
        .runs(
          name: "One device deletes what another edits",
          holds: "Delete-or-keep is decided once, with no record coming back from the dead",
          tier: .lab, Cases.deleteAgainstEdit),
        .notYet(
          name: "Edits to an item that was moved or reordered",
          holds: "The edit follows the item, and the order converges", tier: .lab,
          because: Why.appModel),
        .notYet(
          name: "A parent deleted while a child is added",
          holds: "No orphan is left behind on any device", tier: .lab, because: Why.appModel),
        .runs(
          name: "The same record created on two devices at once",
          holds:
            "One record survives, not two, for things like a default list or a settings record",
          tier: .lab, Cases.createdTwice),
        .notYet(
          name: "A number changed on two devices at once",
          holds: "Both changes count, so neither device's change overwrites the other's",
          tier: .lab, because: Why.appModel),
        .runs(
          name: "iCloud's copy changed since this device last saw it",
          holds:
            "The device merges the newer copy and saves again, instead of failing or "
            + "overwriting it",
          tier: .calibrated, Cases.staleCopy),
      ]),
    FailureGroup(
      id: sharingGroup, name: "Shared data and multiple users",
      cases: [
        .runs(
          name: "Owner and participant edit the same shared note",
          holds: "Both see both edits, from their own accounts", tier: .lab,
          Cases.ownerAndParticipantEdit),
        .runs(
          name: "A participant's access is removed mid-edit",
          holds: "Their pending change is refused, and their copy is removed", tier: .lab,
          Cases.accessRemovedMidEdit),
        .runs(
          name: "A participant leaves the share",
          holds: "The owner keeps everything; the participant keeps nothing", tier: .lab,
          Cases.participantLeaves),
        .notYet(
          name: "A share accepted on a second device",
          holds: "It appears there too, without a duplicate", tier: .live, because: Why.live),
        .runs(
          name: "Read-only participants try to write",
          holds: "The write is refused on the device, before iCloud refuses it", tier: .lab,
          Cases.readOnlyWrite),
        .runs(
          name: "The owner deletes the shared record",
          holds: "It disappears for every participant, and nobody's copy brings it back",
          tier: .lab, Cases.ownerDeletes),
        .notYet(
          name: "Owner and participant on different app versions",
          holds: "Neither saves over fields the other's version doesn't know", tier: .lab,
          because: Why.appModel),
      ]),
    FailureGroup(
      id: "accounts", name: "Accounts",
      cases: [
        .notYet(
          name: "Signed out in the middle of a sync",
          holds: "Nothing is sent to the wrong account, and the app says why sync stopped",
          tier: .calibrated, because: Why.oneAccount),
        .notYet(
          name: "Another Apple ID signed in", holds: "Nothing merges across accounts",
          tier: .calibrated, because: Why.oneAccount),
        .notYet(
          name: "iCloud switched off for the app",
          holds: "Local data is kept, and sync resumes cleanly when it's back", tier: .calibrated,
          because: Why.noAccountStatus),
        .notYet(
          name: "Advanced Data Protection keys reset",
          holds: "The encrypted zone is rebuilt from what the devices hold", tier: .calibrated,
          engineOnly: true,
          because: "The simulated iCloud can't yet reset a zone's encryption keys."),
        .runs(
          name: "Data made before signing in to iCloud",
          holds: "It merges into the account once, with no duplicates", tier: .lab,
          Cases.dataBeforeSignIn),
        .runs(
          name: "The first device on an account that has never used the app",
          holds:
            "Its zone and subscription are created once, even when two devices start at the "
            + "same moment",
          tier: .lab, Cases.firstDevices),
        .notYet(
          name: "iCloud temporarily unavailable for the account",
          holds: "Sync waits and says why, then resumes without losing anything",
          tier: .calibrated, engineOnly: true, because: Why.noAccountStatus),
        .notYet(
          name: "iCloud restricted by Screen Time or device management",
          holds: "The app works locally and says sync is off, rather than failing quietly",
          tier: .lab, engineOnly: true, because: Why.noAccountStatus),
      ]),
    FailureGroup(
      id: "limits", name: "Network and iCloud limits",
      cases: [
        .runs(
          name: "iCloud full",
          holds: "Nothing is dropped, and sending resumes when space returns", tier: .calibrated,
          engineOnly: true, Cases.iCloudFull),
        .runs(
          name: "Rate limited, with a retry-after", holds: "Nothing is sent before the retry-after",
          tier: .calibrated, engineOnly: true, Cases.rateLimited),
        .runs(
          name: "A batch partly fails", holds: "Only the failed records are retried",
          tier: .calibrated, engineOnly: true, Cases.batchPartlyFails),
        .notYet(
          name: "A batch too large to send",
          holds: "It's split, and every record still arrives once",
          tier: .calibrated, because: Why.noSizeLimits),
        .runs(
          name: "The network drops and returns, over and over",
          holds: "No change is lost, and none is sent twice", tier: .lab, Cases.networkDrops),
        .notYet(
          name: "A record too big to save in one piece",
          holds: "It's stored as an asset or chunks, and arrives whole", tier: .lab,
          because: Why.noSizeLimits),
        .notYet(
          name: "A save that timed out, though iCloud kept it",
          holds: "The retry doesn't make a duplicate", tier: .lab, engineOnly: true,
          because: "The simulated network can't yet lose an answer after iCloud kept the save."),
        .runs(
          name: "iCloud unavailable, with a retry-after",
          holds: "Sending waits for the retry-after, then resumes", tier: .calibrated,
          engineOnly: true, Cases.iCloudUnavailable),
        .notYet(
          name: "An asset upload cut off halfway",
          holds: "The record isn't saved pointing at a missing file, and the upload is retried",
          tier: .lab, engineOnly: true, because: Why.noAssetTransfers),
        .notYet(
          name: "A record arrives before its asset",
          holds: "The app shows it's still downloading, and never treats the file as lost",
          tier: .lab, engineOnly: true, because: Why.noAssetTransfers),
      ]),
    FailureGroup(
      id: "lifecycle", name: "The app's own life",
      cases: [
        .runs(
          name: "App killed mid-send", holds: "No change is lost, and none is sent twice",
          tier: .lab, Cases.killedMidSend),
        .notYet(
          name: "Suspended in the background for hours", holds: "It picks up where it left off",
          tier: .live, because: Why.live),
        .notYet(
          name: "A silent push never arrives", holds: "The next fetch catches up anyway",
          tier: .live, because: Why.live),
        .notYet(
          name: "The device's own storage is full",
          holds: "Sync pauses and says why, and nothing is half-written", tier: .lab,
          because: "Simulated devices have no storage of their own to fill yet."),
        .notYet(
          name: "A widget or extension writes while the app is closed",
          holds:
            "The change is sent the next time anything can send, and isn't lost or sent twice",
          tier: .lab, because: Why.appModel),
        .notYet(
          name: "Background App Refresh or Low Power Mode off",
          holds: "The app catches up when it opens, and says it was behind", tier: .live,
          because: Why.live),
        .notYet(
          name: "Two windows of the app editing at once",
          holds: "Both windows' changes are sent, in order, once", tier: .lab,
          because: Why.appModel),
        .notYet(
          name: "Woken in the background by a push",
          holds: "It finishes in the time iOS allows, or saves where it stopped", tier: .live,
          because: Why.live),
      ]),
    FailureGroup(
      id: "schema", name: "Schema and app versions",
      cases: [
        .notYet(
          name: "A field the build saves isn't in Production",
          holds: "The schema check fails the build before it ships", tier: .static,
          because: "The schema check catches it before a build ships, without a test run."),
        .notYet(
          name: "An old app version meets data from a new one",
          holds: "It keeps what it doesn't understand, and saves nothing over it", tier: .lab,
          because: Why.appModel),
        .notYet(
          name: "A user skips three versions",
          holds: "Their data migrates, step by step, with nothing lost", tier: .lab,
          because: Why.appModel),
        .notYet(
          name: "Change token expired", holds: "A full refetch, ending with the same data",
          tier: .calibrated, engineOnly: true,
          because: "The simulated iCloud can't yet expire a device's change token."),
        .runs(
          name: "A new install replays years of deletes",
          holds: "It converges, and the time it takes is measured", tier: .lab,
          Cases.replaysDeletes),
        .runs(
          name: "A zone deleted, purged or reset",
          holds: "Each reason is handled, and nothing comes back from the dead",
          tier: .calibrated, Cases.zonePurged),
        .notYet(
          name: "A field dropped from the model but still in Production",
          holds: "Old versions can keep writing it without breaking new ones", tier: .lab,
          because: Why.appModel),
        .notYet(
          name: "A record type renamed in the model",
          holds: "Old records are carried over, not left behind under the old name", tier: .lab,
          because: Why.appModel),
      ]),
  ]

  public static var cases: [FailureCase] { groups.flatMap(\.cases) }

  private static let sharingGroup = "sharing"

  /// Every case the simulated iCloud can cause, or only the one a replay names.
  public static var runnable: [FailureCase] { runnable(adding: []) }

  /// Every case the simulated iCloud can cause followed by the app's own, or only the one a replay
  /// names. Two cases sharing a name stop the run, since a replay couldn't tell them apart.
  /// `standingIn` gives, by case name, the rows of the app's manual sync checklist each case does
  /// the work of, which `ManualChecklist` reads; a name that matches no case stops the run.
  /// The sharing group runs only with `sharing`, for an app whose devices have the sharing steps,
  /// since every other app would fail each of its cases for having none.
  public static func runnable(
    adding own: [FailureCase], standingIn rows: [String: [String]] = [:], sharing: Bool = false
  ) -> [FailureCase] {
    let catalogue = cases.filter { $0.isRunnable && (sharing || $0.group != sharingGroup) }
    let all = (catalogue + own).map { $0.standing(in: rows[$0.name] ?? []) }
    let names = all.map(\.name)
    let duplicates = Set(names.filter { name in names.count(where: { $0 == name }) > 1 })
    precondition(
      duplicates.isEmpty,
      "More than one case is named \(duplicates.sorted()); rename the app's own")

    let unknown = Set(rows.keys).subtracting(names)
    precondition(
      unknown.isEmpty,
      "standingIn names \(unknown.sorted()), which no case the simulated iCloud runs is named")

    guard let name = Replay.caseName else { return all }

    let named = all.filter { $0.name == name }
    precondition(
      !named.isEmpty,
      "\(Replay.caseVariable) is \(name), which names no case the simulated iCloud runs")
    return named
  }

  /// `count` seeds drawn fresh each run, so every run tries seeds no earlier run did and a failure
  /// prints the one to replay, or only the seed a replay names.
  public static func seeds(_ count: Int) -> [UInt64] {
    if let seed = Replay.seed { return [seed] }

    return (0..<count).map { _ in UInt64.random(in: 1..<1_000_000) }
  }
}

/// The reasons shared by more than one case that can't run yet.
private enum Why {
  static let live =
    "It turns on what iOS or Apple's servers decide at runtime, so it runs on real devices."
  static let appModel =
    "It turns on the app's own data model, which only the app can describe as a case."
  static let oneAccount =
    "The simulated iCloud has one account, so a case can't tell which account a send reached."
  static let noAccountStatus =
    "The simulated iCloud can't yet report an account as unavailable or restricted."
  static let noDeviceClocks = "Simulated devices don't keep clocks of their own yet."
  static let noBackups = "A case can't yet hand the app a backup of its own store to restore."
  static let noSizeLimits = "The simulated iCloud has no size limit on a record or a batch yet."
  static let noAssetTransfers =
    "The simulated iCloud carries an asset with its record, never as an upload of its own."
}
