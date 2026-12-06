# Sync Bench

Catch iCloud sync mistakes before your users do. A free CLI that checks your app's SwiftData and Core
Data models, its iCloud setup in Xcode, and whether CloudKit's Production has the schema your build
saves.

```text
error[lint.unique-constraint]: BrokenSync/Journal.swift:17: `Note.slug` is marked unique.
  CloudKit can't keep a value unique across devices that save offline, so it refuses the constraint.
  Fix: Remove `.unique` or `#Unique`, and merge duplicates in code after a sync instead.
```

## Install

```sh
brew install sync-bench/tap/sync-bench
```

## Run it

In your app's folder. Lint and doctor need no account or token.

```sh
sync-bench lint .
sync-bench doctor .
sync-bench schema check --container iCloud.com.example.app --team ABCDE12345
```

The schema check needs a CloudKit management token, made once:
[making the token](https://syncbench.dev/ci/cloudkit-token).

## On every pull request

```yaml
# .github/workflows/schema-check.yml
name: Sync Bench

on:
  pull_request:

jobs:
  sync-bench:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v5
      - uses: sync-bench/schema-check@v1
```

## More

- [Getting started](https://syncbench.dev/start): every step, with what each check catches
- [Rules](https://syncbench.dev/rules): why each finding fails sync, and how to fix it
- [Set up in CI](https://syncbench.dev/ci): Xcode Cloud, Bitrise, CircleCI, GitLab, and Xcode itself
- [For agents](https://syncbench.dev/agents): every command is also an MCP tool
- [Security](https://syncbench.dev/security): what it reads and sends, the token, and how a release is signed
- [Changelog](CHANGELOG.md)

`examples/broken-sync` is a sample app with one of each mistake, to see every failure first.

## Licence

MIT or Apache 2.0, at your option.

Pull requests aren't accepted, but issues are welcome: https://github.com/sync-bench/sync-bench/issues
