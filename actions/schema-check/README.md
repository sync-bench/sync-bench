# Schema check action

Fails a job when iCloud's Production lacks a type, field or index the app saves or queries, so a
build that would fail on users' devices never ships. The report goes in the job log and the job
summary.

**The schema check runs on a macOS runner.** It reads the container through `xcrun cktool`, which
ships with Xcode.

**The token is a CloudKit management token**, created in the CloudKit Console for the container's
team and kept as a repository secret.

**Name the schema file the app ships with, if it has one.** Without it, the app's side is the
container's Development, which only catches a schema someone forgot to deploy.

```yaml
name: Schema check

on:
  pull_request:

jobs:
  schema-check:
    runs-on: macos-latest
    steps:
      - uses: actions/checkout@v4
      - uses: sync-bench/schema-check@v1
        with:
          container: iCloud.com.example.app
          team: ABCDE12345
          token: ${{ secrets.CLOUDKIT_MANAGEMENT_TOKEN }}
          app: App/Schema.ckdb
```

**Before an upload, pass the signed archive as `build`**, from the step after `xcodebuild
archive`. The job then also fails when the build's iCloud environment entitlement isn't
Production.

**Lint and doctor need no token, and run on Linux.** Lint fails on SwiftData models and Core Data
model files that CloudKit sync refuses, and doctor on a project setup missing something sync
needs. Each finding shows as an annotation on the line it names, in the pull request's diff. Name
them in `checks`, with `schema` too where the job has the token:

```yaml
name: Sync checks

on:
  pull_request:

jobs:
  sync-checks:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: sync-bench/schema-check@v1
        with:
          checks: lint, doctor
```

**`path` is the folder holding the app's `.xcodeproj` and its source**, for lint and doctor. It
defaults to the repository's root.

**A check that couldn't run fails the job too**, like one whose token was refused. The summary says
why and what to do next, so a broken setup never passes as a clean schema.

## Licence

MIT or Apache 2.0, at your option.
