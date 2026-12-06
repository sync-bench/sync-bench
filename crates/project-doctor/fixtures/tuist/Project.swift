import ProjectDescription

let notes: Target = .target(
    name: "Notes",
    destinations: [.iPhone, .iPad],
    product: .app,
    bundleId: "dev.example.notes",
    infoPlist: .extendingDefault(with: [
        "UIBackgroundModes": ["remote-notification"],
        "NotesContainer": "$(NOTES_CONTAINER)",
    ]),
    sources: ["Notes/**"],
    entitlements: .file(path: "Notes/Notes.entitlements"),
    settings: .settings(
        base: ["NOTES_CONTAINER": "iCloud.dev.example.notes"],
        configurations: [
            .debug(name: .debug, settings: ["NOTES_CONTAINER": "iCloud.dev.example.debug"]),
            .release(name: .release, settings: [:]),
        ]
    )
)

let project = Project(
    name: "Notes",
    targets: [
        notes,
        .target(
            name: "Widgets",
            destinations: .iOS,
            product: .appExtension,
            bundleId: "dev.example.notes.widgets",
            entitlements: .dictionary([
                "com.apple.security.application-groups": .array([.string("group.dev.example.notes")]),
            ]),
            dependencies: [.target(name: "Notes")]
        ),
    ]
)
