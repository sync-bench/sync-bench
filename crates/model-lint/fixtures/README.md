# Model lint fixtures

Made-up apps, not anyone's real models.

- `broken` syncs both stores and breaks every rule the lint checks, once each in SwiftData and Core
  Data. Its versioned Core Data model has an older version the lint must skip, a local-only
  configuration whose entity doesn't sync, and its test target has a model that never ships.
- `clean` breaks none.
- `not-synced` breaks rules in stores the app never syncs, so nothing is reported.
