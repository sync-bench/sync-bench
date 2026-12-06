import CoreData
import SwiftData

@Model
final class Draft {
    var title: String

    init(title: String) {
        self.title = title
    }
}

let drafts = try ModelContainer(
    for: Draft.self,
    // cloudKitDatabase: .automatic
    configurations: ModelConfiguration(cloudKitDatabase: .none)
)
let notes = NSPersistentContainer(name: "Notes")
