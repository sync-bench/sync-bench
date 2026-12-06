# Get started with Sync Bench

From nothing to a green check in CI: the free CLI checks an Apple app's iCloud sync setup, its models and its CloudKit schema before a build ships. Each step is one command, with what a pass and a failure print. To see every failure before pointing a command at your own app, run it on examples/broken-sync in the CLI's repo, a sample app with one of each mistake.

## 1. How do I install the Sync Bench CLI?

From Homebrew, on a Mac. One binary carries every command and the MCP server. Checking exported schema files works on any OS. It sends nothing anywhere, with no usage data and no update check; the only thing that reaches the network is Apple's own cktool, when you point a command at a container.

Nothing can be installed yet. The CLI runs on Pikos's own releases first, then gets published to Homebrew and GitHub. Once it is:

```sh
brew install sync-bench/tap/sync-bench
```

## 2. How do I set my app up for Sync Bench in one command?

Run init at the repository's root. It runs doctor on the Xcode project, writes the schema check's CI step for the CI service the repository already uses with the app's container and team filled in, adds the agent skill and a section to AGENTS.md, and lists what's left for you, like adding the token as a secret. It never replaces a file without --force, and --dry-run shows what it would write. The steps below are what it sets up, one at a time.

```sh
sync-bench init
```

A dry run on an app that uses GitHub Actions:

```text
Would set up 3 files for Sync Bench in fixtures/app.

  would write .github/workflows/schema-check.yml
  would write .agents/skills/sync-bench/SKILL.md
  would add a Sync Bench section to AGENTS.md

Next:
  - Add a CloudKit management token to the secrets in GitHub Actions, as https://syncbench.dev/ci/github-actions shows.
  - If the app ships a CloudKit schema file, name it as `app` in .github/workflows/schema-check.yml, so the check reads it rather than Development.

Doctor: Checked the iCloud setup of 1 target, and found nothing missing.
```

## 3. How do I check my Xcode project's iCloud setup?

Run doctor in the folder holding the .xcodeproj. It checks each target's Release entitlements for iCloud with CloudKit, a container, push and the remote-notification background mode, and that every container named in code is one the app is entitled to.

```sh
sync-bench doctor .
```

A project with nothing missing:

```text
Checked the iCloud setup of 1 target, and found nothing missing.
```

The broken-sync sample app:

```text
Found 2 problems in the iCloud setup of 1 target.

error[doctor.push-missing]: BrokenSync: `BrokenSync/BrokenSync.entitlements` has no `aps-environment` entitlement.
  CloudKit can't tell the app about a change, so another device's edits arrive only when the app next fetches on its own.
  Fix: Add the Push Notifications capability to the target.
  Apple calls this: APS Environment Entitlement
  More: https://syncbench.dev/rules/doctor-push-missing

error[build.icloud-environment-not-production]: BrokenSync: The build's iCloud environment entitlement is `Development`, not `Production`.
  App Store Connect refuses the upload, and a Mac build shipped outside the store syncs with Development, apart from every user on Production.
  Fix: Set `com.apple.developer.icloud-container-environment` to `Production` in the app's entitlements, or export the archive with `iCloudContainerEnvironment` set to `Production`.
  Apple calls this: iCloud Container Environment
  More: https://syncbench.dev/rules/build-icloud-environment-not-production
```

## 4. How do I check my SwiftData or Core Data models work with CloudKit?

Run lint on the app's source folder. It finds what CloudKit sync refuses in a model, like a unique constraint, a required attribute with no default or a relationship with no inverse, each of which stops the store loading once sync is on.

```sh
sync-bench lint .
```

Models CloudKit accepts:

```text
Checked 4 models for what CloudKit sync refuses, and found nothing.
```

The broken-sync sample app:

```text
Found 3 problems in 3 models that CloudKit sync refuses. With sync turned on, the app's store fails to load until each is fixed.

error[lint.unique-constraint]: BrokenSync/Journal.swift:17: `Note.slug` is marked unique.
  CloudKit can't keep a value unique across devices that save offline, so it refuses the constraint.
  Fix: Remove `.unique` or `#Unique`, and merge duplicates in code after a sync instead.
  Apple calls this: Syncing model data across a person's devices
  More: https://syncbench.dev/rules/lint-unique-constraint

error[lint.relationship-required]: BrokenSync/Journal.swift:22: `Note.journal` is a relationship that isn't optional.
  Related records sync one at a time and in any order, so one can arrive before what it points to.
  Fix: Make its type optional with `?`, and handle nil where it's read.
  Apple calls this: Syncing model data across a person's devices
  More: https://syncbench.dev/rules/lint-relationship-required

error[lint.relationship-without-inverse]: BrokenSync/Journal.swift:24: `Note.mood` points to `Mood` and has no inverse.
  CloudKit stores a relationship from both ends, so it needs the inverse to keep them in step.
  Fix: Add a property on `Mood` that points back to `Note`, and name the pair with `@Relationship(inverse:)` on one side.
  Apple calls this: Syncing model data across a person's devices
  More: https://syncbench.dev/rules/lint-relationship-without-inverse
```

## 5. How do I check my CloudKit schema is deployed to Production?

Run the schema check against the container, with the schema file the app ships if it has one. It fails on any record type, field or index the app saves or queries that Production lacks, which works on every developer's device and fails on every user's. It reads the container through Xcode's cktool, with a CloudKit management token saved once with xcrun cktool save-token.

```sh
sync-bench schema check --container iCloud.com.example.app --team ABCDE12345 --app App/Schema.ckdb
```

Pikos's real check, once Production has everything:

```text
Production matches Development. Checked against Development alone, so what Production lacks is a note: check in a schema file the app ships with to make it an error.
```

Pikos's real check, on a field Production lacked:

```text
1 error between the app's schema file and Production will fail on users' devices.

error[schema.field-missing-in-production]: Production has no field `file` on `body`, which the app's schema file declares.
  Every save of a `body` record that sets `file` fails on a user's device.
  Fix: Deploy the schema from Development to Production in the CloudKit Console before the build ships.
  Apple calls this: Deploy Schema Changes
```

More: [Why Production can't be undone](https://syncbench.dev/guides/cloudkit-schema-production)

## 6. How do I fail a build when the CloudKit schema isn't in Production?

Run the same check in CI. On GitHub Actions it's one workflow file, with the token as a repository secret named CLOUDKIT_MANAGEMENT_TOKEN. Pass the signed archive as build, and a build signed for iCloud's Development environment fails too.

```sh
# .github/workflows/schema-check.yml
name: Sync Bench

on:
  pull_request:

permissions:
  contents: read

jobs:
  sync-bench:
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v5
        with:
          persist-credentials: false
      - uses: sync-bench/schema-check@v1
        with:
          container: iCloud.com.example.app
          team: ABCDE12345
          token: ${{ secrets.CLOUDKIT_MANAGEMENT_TOKEN }}
          app: App/Schema.ckdb
```

A build signed for Development:

```text
Production matches Development. Checked against Development alone, so what Production lacks is a note: check in a schema file the app ships with to make it an error.
The build is signed for iCloud's Development environment, not Production.

error[build.icloud-environment-not-production]: The build's iCloud environment entitlement is `Development`, not `Production`.
  App Store Connect refuses the upload, and a Mac build shipped outside the store syncs with Development, apart from every user on Production.
  Fix: Set `com.apple.developer.icloud-container-environment` to `Production` in the app's entitlements, or export the archive with `iCloudContainerEnvironment` set to `Production`.
  Apple calls this: iCloud Container Environment
  More: https://syncbench.dev/rules/build-icloud-environment-not-production
```

More: [Xcode Cloud, Bitrise, CircleCI and GitLab](https://syncbench.dev/ci)

## 7. How do I connect a coding agent to Sync Bench?

Add the CLI as an MCP server. Every command is also a tool, answering with the same JSON as --json, so an agent can check the schema, the models and the project setup on its own. A skill tells it when each one applies.

```sh
claude mcp add sync-bench -- sync-bench mcp
```

More: [Other agents, and the skill](https://syncbench.dev/agents)

## What the free tools can't see

They read an app's files and one container. They can't see sync itself: what each device sent, received and was refused, or a failure that only shows with three devices and a full iCloud. That's the Sync Bench app, with a test lab, a replay of every device on one timeline and an inspector. It isn't built yet. [Join the waitlist](https://syncbench.dev/#notify) to hear when it is.

## Licence

MIT or Apache 2.0, at your option.

Pull requests aren't accepted, but issues are welcome: https://github.com/sync-bench/sync-bench/issues
