# Changelog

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
