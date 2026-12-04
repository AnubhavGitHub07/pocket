import Foundation
import OBAPocketCore

typealias Words = LocalizedStringResource

extension Locale {
    /// "4.2 MB", in this locale. Zero as a number ("0 bytes"), not "Zero
    /// KB": a download starts at zero.
    func fileSize(_ bytes: UInt64) -> String {
        Int64(clamping: bytes).formatted(.byteCount(style: .file, spellsOutZero: false).locale(self))
    }

    /// "Nov 21": the day `date` falls on in `calendar`'s time zone.
    func shortDay(_ date: Date, calendar: Calendar) -> String {
        var style = Date.FormatStyle(locale: self, calendar: calendar).month(.abbreviated).day()
        style.timeZone = calendar.timeZone
        return date.formatted(style)
    }

    /// `words` in this locale's language, its numbers written this locale's
    /// way. The models take a locale (`.current` in the app) so tests can
    /// check other languages.
    func text(_ words: Words) -> String {
        var words = words
        words.locale = self
        return String(localized: words)
    }
}

/// What to tell a rider when something fails.
func riderMessage(for error: any Error, locale: Locale = .current) -> String {
    guard let error = error as? PocketError else {
        return locale.text("Something went wrong. Try again.")
    }
    return error.problem.text(locale: locale)
}

/// A real-time feed's `unavailable` reason, in the rider's language.
func realtimeProblem(_ message: String, locale: Locale = .current) -> String {
    RiderProblem(message: message).text(locale: locale)
}

extension RiderProblem {
    /// The problem in the rider's language.
    func text(locale: Locale = .current) -> String {
        switch self {
        case .notSetUp:
            locale.text("OneBusAway Pocket isn’t set up yet. Choose your transit agency to start.")
        case .offline:
            locale.text("Couldn’t connect. Check your internet connection and try again.")
        case let .serverError(status?):
            locale.text(Words(
                "The server answered with an error (HTTP \(String(status))). Check the link and try again.",
                comment: "A feed download failed. The variable is the HTTP status code, such as 404."
            ))
        case .serverError(nil):
            locale.text("The server answered with an error. Check the link and try again.")
        case let .invalidURL(url):
            locale.text(Words(
                "“\(url)” isn’t a web address. Links start with https://.",
                comment: "The variable is the text the rider entered as a link."
            ))
        case let .invalidHeader(name):
            locale.text(Words(
                "The header “\(name)” can’t be sent. Check its name and value for spaces or line breaks.",
                comment: "A custom header in Your Agency’s Feeds has characters it can’t have. The variable is the header’s name, as the rider typed it."
            ))
        case .notAGTFSZip:
            locale.text("That link didn’t download a GTFS schedule. Check that it points to the agency’s GTFS .zip file.")
        case let .badSchedule(detail):
            locale.text(Words(
                "The agency’s schedule couldn’t be read: \(detail).",
                comment: "The variable is a technical reason, in English, such as “stops.txt is missing”."
            ))
        case let .unknownStop(id):
            locale.text(Words(
                "Stop \(id) isn’t in this agency’s schedule.",
                comment: "The variable is the stop’s number or ID."
            ))
        case .canceled:
            locale.text("Setup was canceled.")
        case let .storage(detail):
            locale.text(Words(
                "Couldn’t save to this device: \(detail).",
                comment: "The variable is a technical reason from the system, in English."
            ))
        case .realtimeUnreadable:
            locale.text("The real-time feed couldn’t be read.")
        case let .other(message):
            message
        }
    }
}
