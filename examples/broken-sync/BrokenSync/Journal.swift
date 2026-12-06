import Foundation
import SwiftData

@Model
final class Journal {
    var name: String = ""
    var notes: [Note]?

    init(name: String) {
        self.name = name
    }
}

@Model
final class Note {
    // Finding: lint.unique-constraint
    @Attribute(.unique) var slug: String = ""
    var title: String = ""
    // Finding: schema.field-missing-in-production, since Production was deployed before it was added
    var pinned: Bool = false
    // Finding: lint.relationship-required
    @Relationship(inverse: \Journal.notes) var journal: Journal
    // Finding: lint.relationship-without-inverse
    var mood: Mood?

    init(slug: String, title: String, journal: Journal) {
        self.slug = slug
        self.title = title
        self.journal = journal
    }
}

@Model
final class Mood {
    var label: String = ""

    init(label: String) {
        self.label = label
    }
}
