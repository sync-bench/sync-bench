# Project doctor fixtures

Made-up Xcode projects, not anyone's real app. Each is the smallest `project.pbxproj` the doctor
reads: targets, their configuration lists and build settings.

- `clean` is set up for sync. Its Debug configuration and its widget have no iCloud, and neither
  is reported.
- `broken` misses each piece once across an iOS and a Mac target, and lists a container ID without
  its `iCloud.` prefix. Its test target names a container nobody lists, which is skipped.
- `no-icloud` turns iCloud on nowhere. Its `App` folder holds no project.
