import Foundation
import OBAPocketCore

/// How far ahead the app shows buses, shared with the widget.
enum ArrivalWindow {
    /// Arrivals from 5 minutes ago to this many minutes ahead.
    static let minutes: UInt32 = 35

    static var noBuses: Words {
        Words("No buses in the next \(Int(minutes)) minutes.", comment: "No arrivals at a stop soon. The variable is a number of minutes.")
    }
}

/// A stop with the text shown and read for it, made once in the rider's
/// language when the stop arrives rather than on each redraw.
struct StopListing: Identifiable, Equatable, Sendable {
    let stop: StopSummary
    /// "Southbound · Stop 431".
    let meta: String
    /// "Stop 431": what a rider might say to Voice Control.
    let number: String
    /// "Southbound · Stop 431 · E Line, 21": a search result's line.
    let detail: String

    var id: String { stop.id }

    init(_ stop: StopSummary, locale: Locale) {
        self.stop = stop
        meta = stopMeta(stop, locale: locale)
        number = stopNumber(stop.code ?? stop.id, locale: locale)
        if stop.routes.isEmpty {
            detail = meta
        } else {
            let routes = stop.routes.formatted(.list(type: .and, width: .narrow).locale(locale))
            detail = locale.text(Words("\(meta) · \(routes)", comment: "A search result: the stop’s direction and number, then the routes that stop there."))
        }
    }
}

/// "Southbound · Stop 431".
func stopMeta(_ stop: StopSummary, locale: Locale = .current) -> String {
    stopMeta(number: stop.code ?? stop.id, direction: stop.direction, locale: locale)
}

/// "Southbound · Stop 431", from the stop's number and compass direction.
func stopMeta(number: String, direction compass: String?, locale: Locale = .current) -> String {
    guard let direction = compass.flatMap({ directionName($0, locale: locale) }) else {
        return stopNumber(number, locale: locale)
    }
    return locale.text(Words(
        "\(direction) · Stop \(number)",
        comment: "Which way a stop’s buses go, then its number: “Southbound · Stop 431”."
    ))
}

/// "Stop 431".
func stopNumber(_ number: String, locale: Locale = .current) -> String {
    locale.text(Words("Stop \(number)", comment: "A stop’s number (or ID), as riders see it on the sign."))
}

/// "Southbound", for GTFS's compass directions.
func directionName(_ compass: String, locale: Locale = .current) -> String? {
    let name: Words? = switch compass.uppercased() {
    case "N": Words("Northbound", comment: "Direction of travel at a stop.")
    case "S": Words("Southbound", comment: "Direction of travel at a stop.")
    case "E": Words("Eastbound", comment: "Direction of travel at a stop.")
    case "W": Words("Westbound", comment: "Direction of travel at a stop.")
    case "NE": Words("Northeastbound", comment: "Direction of travel at a stop.")
    case "NW": Words("Northwestbound", comment: "Direction of travel at a stop.")
    case "SE": Words("Southeastbound", comment: "Direction of travel at a stop.")
    case "SW": Words("Southwestbound", comment: "Direction of travel at a stop.")
    default: nil
    }
    return name.map(locale.text)
}

/// My Stops' words, which the widget shares.
enum MyStopsText {
    /// A saved stop the agency's latest schedule doesn't have.
    static func gone(locale: Locale = .current) -> String {
        locale.text(Words("No longer in this agency’s schedule", comment: "My Stops: a saved stop that isn’t in the agency’s latest schedule."))
    }

    static func failed(locale: Locale = .current) -> String {
        locale.text(Words("Couldn’t get times", comment: "My Stops: the saved stops’ arrival times failed to load."))
    }

    /// "Scheduled times · 8:52 PM": no real-time, as of `time`.
    static func scheduled(at time: String, locale: Locale = .current) -> String {
        locale.text(Words("Scheduled times · \(time)", comment: "My Stops: times are from the timetable only, as of the time shown (8:52 PM)."))
    }
}
