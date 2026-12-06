import CloudKit

let notes = CKContainer(identifier: "iCloud.dev.example.notes")
let other = CKContainer(identifier: "iCloud.dev.example.other")

func container(for suffix: String) -> CKContainer {
    CKContainer(identifier: "iCloud.dev.example.\(suffix)")
}
