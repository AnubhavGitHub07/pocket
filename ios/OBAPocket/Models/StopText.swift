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
