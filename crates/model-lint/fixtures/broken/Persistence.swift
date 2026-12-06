import CoreData
import SwiftData

let shelf = NSPersistentCloudKitContainer(name: "Shelf")
let trips = try ModelContainer(for: Trip.self, Stop.self, Guide.self)
