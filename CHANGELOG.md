# Changelog

## 0.1.0 · 2026-12-05

### New

- Results, findings and errors render as sentences and versioned json, with every error code in one catalogue
- Read cloudkit schema files, exported or hand-written, into a model
- Compare an app's schema with production, each difference a finding on what fails for users
- Sync-bench schema check compares two schema files, as sentences or json, with exit codes
- An index production lacks fails the queries that use it
- Check a container's environments through cktool with --container and --team
- Serve the schema check as an MCP tool with sync-bench mcp
- Fail a GitHub job when Production lacks what the app's schema needs
- Flag grants the app's schema gives that Production lacks
- Fail a build before upload unless its iCloud environment is Production
- A CLI reference page generated from the CLI's own flags, with the check's real JSON
- Run the schema check from Xcode Cloud, Bitrise, CircleCI and GitLab
- Flag SwiftData and Core Data models that CloudKit sync refuses
- Check an Xcode project's setup for what iCloud sync needs
- Say what each CloudKit error means and what to do, with a site page per error
- Plan a deploy to Production, marking each change it can never undo
- One agent skill for every free command, also served as an AGENTS.md section
- A getting-started walkthrough from install to a green check in CI, as a page and as markdown
- Copy the free CLI and the Action out to their public repos on each version tag
- Add a sample app with one of each mistake the free commands catch, and show its output on /start
- Set an app up for sync-bench in one command, writing its CI step, agent skill and AGENTS.md section
- Show lint, doctor and schema check findings in Xcode's issue navigator from a build phase
- Run lint and doctor without a token and annotate each finding on its line in the pull request
- Give every lint and doctor rule a page, linked from each finding and printed by explain
- Ship zsh, bash and fish completions and a man page per command, installed by the Homebrew formula
- Add the probe's recording format, its json schema, swift writer and match definition
- Record what the sync engine does across an icloud sign-out and sign-in to another account
- Record a zone deleted by the app, by the user from settings, and the documented encryption reset
- Record a network cut and resume, and an edit arriving while the app is in the background
- Say per scenario and device what icloud did in a probe recording, from the cli and mcp
- A simulated run writes one recording per device in the probe's format, read and matched like the probe's
