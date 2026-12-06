import Foundation
import OBAPocketCore

/// Made-up downtown Seattle buses: the demo service's (UI tests, previews)
/// and the widget gallery's, so the two never drift apart. The widget
/// extension compiles this file too.
enum DemoSeattle {
    static let rapidRide = "B21E28"

    /// Route, colour, headsign, minutes away, status.
    typealias Bus = (route: String, color: String?, headsign: String, minutes: Int64, status: ArrivalStatus)

    /// 3rd Ave & Pike St, southbound: the widget gallery's stop.
    static let pike: (stop: StopSummary, buses: [Bus]) = (
        StopSummary(id: "431", code: "431", name: "3rd Ave & Pike St", lat: 47.6098, lon: -122.3381, direction: "S", routes: ["E Line", "D Line", "C Line", "21"]),
        [
            ("E Line", rapidRide, "Downtown Seattle", 0, .early(minutes: 3)),
            ("D Line", rapidRide, "Uptown", 5, .early(minutes: 2)),
            ("C Line", rapidRide, "West Seattle Alaska Junction", 5, .late(minutes: 2)),
            ("21", nil, "Westwood Village via 35th Ave SW", 15, .late(minutes: 5)),
            ("D Line", rapidRide, "Uptown", 20, .canceled),
            ("21", nil, "Westwood Village via 35th Ave SW", 30, .scheduled),
        ]
    )

    /// `buses` as arrivals from `now`.
    static func arrivals(_ buses: [Bus], now: Date) -> [ArrivalItem] {
        buses.enumerated().map { index, bus in
            let predicted = now.unixTime + bus.minutes * 60
            let deviation: Int64 = switch bus.status {
            case let .early(m): -Int64(m)
            case let .late(m): Int64(m)
            default: 0
            }
            let predictedTime: Int64? = switch bus.status {
            case .early, .late, .onTime: predicted
            default: nil
            }
            return ArrivalItem(
                tripId: "\(bus.route)-\(index)", routeId: bus.route, routeName: bus.route,
                routeColor: bus.color, routeTextColor: bus.color == nil ? nil : "FFFFFF",
                headsign: bus.headsign, scheduledTime: predicted - deviation * 60,
                predictedTime: predictedTime, minutesUntil: bus.minutes, status: bus.status
            )
        }
    }
}
