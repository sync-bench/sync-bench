# App build fixtures

Made-up apps, not anyone's real build. Each executable is an empty C `main`, ad-hoc signed with
`codesign -s - -f --entitlements <file>` so its entitlements sit in a real code signature. The
container, `iCloud.dev.syncbench.example`, doesn't exist.

- `production.xcarchive` is shaped like an iOS archive, with a binary Info.plist as Xcode writes one.
- `development/Example.app` is shaped like a Mac app.
- `unset/Example.app` names no iCloud environment.
