# Changelog

## 0.1.1 · 2026-12-05

### New

- The GitHub Action needs no inputs: it runs lint and doctor, and the schema check once a container is set
- The GitHub Action installs the CLI in seconds instead of compiling it, and runs it only if it matches its published checksum
- The GitHub Action puts `sync-bench` on the job's `PATH`, so later steps can run it too
- The GitHub Action skips doctor with a warning in a repository with no Xcode project, as when XcodeGen or Tuist generates it

## 0.1.0 · 2026-12-05

### New

- Check an app's CloudKit schema against Production, with each difference said as what fails for users
- Read CloudKit schema files, exported or hand-written
- Compare two schema files with `sync-bench schema check`, as sentences or JSON, with exit codes
- Check a container's environments directly with `--container` and `--team`, through Apple's cktool
- Flag an index Production lacks, since every query that uses it fails
- Flag grants the app's schema gives that Production lacks
- Plan a deploy to Production, marking each change that can never be undone
- Fail a build before upload unless its iCloud environment is Production
- Fail a GitHub job when Production lacks what the app's schema needs
- Run the schema check from Xcode Cloud, Bitrise, CircleCI and GitLab
- Flag SwiftData and Core Data models that CloudKit sync refuses, with `sync-bench lint`
- Check an Xcode project's setup for what iCloud sync needs, with `sync-bench doctor`
- Run lint and doctor in a pull request without a token, with each finding marked on its line
- Show lint, doctor and schema check findings in Xcode's issue navigator from a build phase
- Give every lint and doctor rule a page, linked from each finding and printed by `sync-bench explain`
- Say what each CloudKit error means and what to do about it, with a page per error on the site
- Set an app up in one command with `sync-bench init`, which writes its CI step, agent skill and AGENTS.md section
- Serve every command as an MCP tool with `sync-bench mcp`
- One agent skill for every free command, also as an AGENTS.md section
- Print results, findings and errors as sentences or versioned JSON, with every error code in one catalogue
- Say what real iCloud did in a probe recording, per scenario and device, with `sync-bench recording summarize`
- Publish the probe's recording format as a JSON schema
- Ship zsh, bash and fish completions and a man page per command, installed by the Homebrew formula
- A sample app with one of each mistake the free commands catch, with its output shown on /start
- A getting-started walkthrough from install to a green check in CI, as a page and as markdown
- A CLI reference page generated from the CLI's own flags, with the check's real JSON
