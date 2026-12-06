# Changelog

## 0.1.4 · 2026-12-06

Doctor reads XcodeGen and Tuist projects, and the pull request shows each finding on the file it's about.

- **Doctor reads XcodeGen and Tuist projects.** It reads `project.yml` or `Project.swift` without generating the Xcode project, so the Action runs doctor on them instead of skipping it.
- **Findings land on their file.** A pull request annotation is titled with what's wrong, like "No target turns on iCloud", and doctor's findings point at the entitlements, Info.plist or spec they're about.
- **The job summary links each finding** to its rule page and to its line in the pull request.
- **A field only Production has no longer fails a build.** Production keeps the field, so `schema check` gives a note. `schema plan` still makes it an error, because the deploy would fail.
- **Linux on arm64.** The Action and Homebrew install on arm runners.

<!-- more -->

### The lab, early

- **`sync-bench lab` runs a catalogue of iCloud sync failures against an app's own sync code** on the simulated iCloud, with `swift test` or `xcodebuild test`, and prints the command that replays any failure. It needs the Swift package that ships with each release. The simulated iCloud isn't checked against recordings of real iCloud yet, so treat a pass as a good sign, not proof.

### Fixed

- **Off a Mac, the schema check says it needs cktool**, which only runs on macOS, instead of blaming CloudKit.

## 0.1.3 · 2026-12-06

The Action's log reads as one report, and a repository can't turn the tools against the machine running them.

- **The Action's log reads as one report.** Each check gets a heading with its result, the log ends by saying which checks failed, and each annotation prints once instead of twice. The job summary opens with a table of results.
- **A repository can't turn the tools against you.** `sync-bench init` won't write through a symlink, a container or team ID only reaches the workflow it writes when it's shaped like one, and a file name can't fake an annotation or send a terminal escape.
- **The CloudKit token stays off the command line.** cktool gets it from its environment, where another process can't read it, and the Action masks it in the log.
- **Releases are signed in a job that runs no third-party code**, and every action is pinned to a commit. The recipes for Bitrise, CircleCI, GitLab and Xcode Cloud download a release checked against its checksum instead of building from main.
- **Doctor names the entitlements file** when no target turns on iCloud, and says what to add when XcodeGen or Tuist writes the project.

<!-- more -->

### Checks

- **A container ID that isn't one is a finding.** Doctor flags a container in the entitlements that isn't shaped like `iCloud.` and a bundle ID, and `--container` or `--team` shaped wrong is a usage error.
- **A huge, linked or deeply nested file stops the check** with a sentence saying what was found, instead of filling memory or crashing. Lint and doctor skip folders that are symlinks.
- **The schema check's summary** gives the schema and the build a line each.

### MCP

- **`init` over MCP can't replace a file,** and every path has to be inside the server's working folder.

### The repositories

- **Pull requests from outside are closed** with a note pointing to issues, which stay open. Report a vulnerability privately through GitHub, as each repository's SECURITY.md says.

## 0.1.2 · 2026-12-06

The GitHub Action works on Linux runners again.

- **The Action installs on `ubuntu-latest`.** Since 0.1.1 the install step stopped on Linux runners with "Not found in archive". Every release is now installed by the Action on both a Mac and a Linux runner before it publishes.

## 0.1.1 · 2026-12-05

The GitHub Action needs nothing set up, and it installs in seconds.

- **No inputs needed.** With none, the Action runs lint and doctor on any runner, Linux included. Name a container and it adds the schema check.
- **Installs in seconds.** It downloads a prebuilt CLI and runs it only if it matches its published checksum.
- **`sync-bench` is on the job's `PATH`**, so later steps can run it too.
- **No Xcode project, no failed job.** When XcodeGen or Tuist generates the project, the Action skips doctor with a warning.

## 0.1.0 · 2026-12-05

The first release: a free CLI that checks your CloudKit schema against Production, your models, and your project's iCloud setup, from a terminal, CI or a coding agent.

- **The schema check.** `sync-bench schema check` compares the schema your app ships with Production, and says each gap as what fails for your users. It reads exported or hand-written schema files, or a container's environments through Apple's cktool.
- **Lint for models CloudKit refuses.** `sync-bench lint` finds SwiftData and Core Data models that stop the store loading once sync is on, like a unique constraint or a relationship that isn't optional.
- **Doctor for your project's iCloud setup.** `sync-bench doctor` finds what the Xcode project is missing, like the push entitlement, or a container the code names that the entitlements don't list.
- **On every pull request.** The GitHub Action fails the job on a finding and marks it on its line. Lint and doctor need no token.
- **Every command is an MCP tool** through `sync-bench mcp`, so a coding agent can run the same checks.

<!-- more -->

### Schema check

- **Indexes and grants count too.** An index Production lacks fails every query that uses it, and a grant the app's schema gives that Production lacks is flagged.
- **Plan a deploy** with `sync-bench schema plan`, which marks each change to Production that can never be undone.
- **A build signed for Development fails before upload.** Pass the archive and the check fails unless its iCloud environment is Production, since App Store Connect refuses it otherwise.

### CI and Xcode

- **Xcode Cloud, Bitrise, CircleCI and GitLab** run the schema check too, each with its own setup page.
- **Findings show in Xcode's issue navigator** from a build phase, next to the line they name.
- **`sync-bench init` sets an app up in one go.** It writes the CI step, the agent skill and a section for `AGENTS.md`.

### Explaining what went wrong

- **Every lint and doctor rule has a page**, linked from each finding. `sync-bench explain` prints it too.
- **CloudKit errors explained.** `sync-bench explain` says what an error means and what to do about it, and each one has a page on the site.

### Command line and MCP

- **Sentences or versioned JSON** from every command, with exit codes, and every error code in one catalogue.
- **One agent skill** covers every free command, and also comes as a section for `AGENTS.md`.
- **Completions and man pages** for zsh, bash and fish, installed by the Homebrew formula.
- **`sync-bench recording summarize`** says what real iCloud did in a probe recording, per scenario and device. The recording format is published as a JSON schema.

### Trying it first

- **A sample app with one of each mistake**, in `examples/broken-sync`, with its output on the getting-started page.
- **A getting-started walkthrough** from install to a green check in CI, and a CLI reference built from the CLI's own flags.
