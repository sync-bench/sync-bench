import Foundation
import SwiftData

@Model
final class Trip {
    @Attribute(.unique) var code: String = ""
    var name: String
    var startsOn: Date?
    @Relationship(deleteRule: .deny, inverse: \Stop.trip)
    var stops: [Stop]
    var guide: Guide?

    var title: String { name.capitalized }

    init(name: String) {
        self.name = name
        self.stops = []
    }
}

@Model
final class Stop {
    #Unique<Stop>([\.place, \.trip])

    var place: String = ""
    var trip: Trip?

    init(place: String) {
        self.place = place
    }
}

@Model
final class Guide {
    var name: String?

    init() {}
}
