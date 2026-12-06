import SwiftData
import SwiftUI

@main
struct BrokenSyncApp: App {
    let container = try! ModelContainer(
        for: Journal.self, Note.self, Mood.self,
        configurations: ModelConfiguration(
            cloudKitDatabase: .private("iCloud.dev.syncbench.broken-sync")
        )
    )

    var body: some Scene {
        WindowGroup {
            Text("Broken Sync")
        }
        .modelContainer(container)
    }
}
