import Foundation
import OBAPocketCore

/// A colour as 8-bit sRGB components.
struct RGB: Equatable, Hashable, Sendable {
    var red: UInt8
    var green: UInt8
    var blue: UInt8

    init(_ red: UInt8, _ green: UInt8, _ blue: UInt8) {
        self.red = red
        self.green = green
        self.blue = blue
    }

    /// Parses GTFS's `RRGGBB` (a leading `#` is tolerated).
    init?(hex: String) {
        var text = hex.trimmingCharacters(in: .whitespaces)
        if text.hasPrefix("#") { text.removeFirst() }
        guard text.count == 6, let value = UInt32(text, radix: 16) else { return nil }
        self.init(UInt8(value >> 16 & 0xFF), UInt8(value >> 8 & 0xFF), UInt8(value & 0xFF))
    }

    /// WCAG relative luminance, 0 (black) to 1 (white).
    var luminance: Double {
        func channel(_ c: UInt8) -> Double {
            let v = Double(c) / 255
            return v <= 0.03928 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * channel(red) + 0.7152 * channel(green) + 0.0722 * channel(blue)
    }

    static let white = RGB(0xFF, 0xFF, 0xFF)
    static let black = RGB(0, 0, 0)
}

/// A route badge's colours, from the agency's feed.
struct RouteBadgeColors: Equatable, Hashable, Sendable {
    var background: RGB
    var text: RGB
}

/// How a row's text is coloured: the status colours, plus muted grey.
enum ArrivalTone: Equatable, Sendable {
    case early, late, onTime, scheduled, muted
}

/// One arrival, ready to show: "E Line · Downtown Seattle · 8:52 PM · 3 min
/// early · now".
struct ArrivalRow: Identifiable, Equatable, Sendable {
    let id: String
    let route: String
    /// `nil`: the route has no colour of its own; use the default badge.
    let badge: RouteBadgeColors?
    let headsign: String
    /// "9:01 PM · 3 min late".
    let detail: String
    let tone: ArrivalTone
    /// "now", "4", or "—" when canceled.
    let minutes: String
    /// "min", or empty.
    let unit: String
    /// "now", "4 min": for compact rows.
    let shortMinutes: String
    let minutesTone: ArrivalTone
    /// Canceled, or not stopping here: drawn struck through.
    let isCanceled: Bool
    let accessibilityLabel: String
}

/// Turns the core's arrivals into rows, in the agency's time zone.
struct ArrivalFormatter: Sendable {
    var timeZone: TimeZone = .current
    var locale: Locale = .current

    /// "8:52 PM".
    func time(_ unix: Int64) -> String {
        var style = Date.FormatStyle(date: .omitted, time: .shortened)
        style.timeZone = timeZone
        style.locale = locale
        return Date(unixTime: unix).formatted(style)
    }

    func row(_ item: ArrivalItem) -> ArrivalRow {
        let shown = time(item.predictedTime ?? item.scheduledTime)
        let due = item.minutesUntil <= 0
        let minutes = due ? "now" : String(item.minutesUntil)
        let unit = due ? "" : "min"
        let spokenWhen = due
            ? "now"
            : "in \(item.minutesUntil) \(item.minutesUntil == 1 ? "minute" : "minutes")"
        let base = "\(item.routeName) to \(item.headsign)"

        func make(
            detail: String, tone: ArrivalTone, spokenStatus: String
        ) -> ArrivalRow {
            ArrivalRow(
                id: "\(item.tripId)@\(item.scheduledTime)", route: item.routeName,
                badge: badge(item), headsign: item.headsign, detail: detail, tone: tone,
                minutes: minutes, unit: unit, shortMinutes: due ? "now" : "\(minutes) min",
                minutesTone: tone, isCanceled: false,
                accessibilityLabel: "\(base), \(spokenWhen), \(spokenStatus)"
            )
        }
        func notComing(_ what: String, spoken: String) -> ArrivalRow {
            let scheduled = time(item.scheduledTime)
            return ArrivalRow(
                id: "\(item.tripId)@\(item.scheduledTime)", route: item.routeName,
                badge: badge(item), headsign: item.headsign,
                detail: "\(what) · was \(scheduled)", tone: .early,
                minutes: "—", unit: "", shortMinutes: "—", minutesTone: .muted,
                isCanceled: true,
                accessibilityLabel: "\(base), \(spoken), was due at \(scheduled)"
            )
        }

        switch item.status {
        case let .early(m):
            return make(detail: "\(shown) · \(m) min early", tone: .early, spokenStatus: spokenMinutes(m, "early"))
        case let .late(m):
            return make(detail: "\(shown) · \(m) min late", tone: .late, spokenStatus: spokenMinutes(m, "late"))
        case .onTime:
            return make(detail: "\(shown) · on time", tone: .onTime, spokenStatus: "on time")
        case .scheduled:
            return make(detail: "\(shown) · scheduled", tone: .scheduled, spokenStatus: "scheduled")
        case let .frequent(every):
            return make(
                detail: "\(shown) · every \(every) min", tone: .scheduled,
                spokenStatus: "every \(every) minutes"
            )
        case .canceled:
            return notComing("Canceled", spoken: "canceled")
        case .skipped:
            return notComing("Not stopping here", spoken: "not stopping here")
        }
    }

    private func spokenMinutes(_ m: UInt32, _ word: String) -> String {
        "\(m) \(m == 1 ? "minute" : "minutes") \(word)"
    }

    private func badge(_ item: ArrivalItem) -> RouteBadgeColors? {
        guard let background = item.routeColor.flatMap(RGB.init(hex:)) else { return nil }
        // The agency's text colour, or whichever of black and white reads
        // better on the background.
        let text = item.routeTextColor.flatMap(RGB.init(hex:))
            ?? (background.luminance > 0.179 ? .black : .white)
        return RouteBadgeColors(background: background, text: text)
    }
}
