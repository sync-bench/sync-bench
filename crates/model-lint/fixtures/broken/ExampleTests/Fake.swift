import SwiftData

@Model
final class Fake {
    @Attribute(.unique) var name: String

    init(name: String) {
        self.name = name
    }
}
