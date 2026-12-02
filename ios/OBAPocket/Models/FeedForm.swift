import Foundation
import OBAPocketCore

/// "Your Agency's Feeds": the links a rider pastes, and what's wrong with
/// them.
struct FeedForm: Equatable {
    enum Field: Hashable {
        case staticURL, tripUpdatesURL, vehiclePositionsURL, headerName, headerValue
    }

    var staticURL = ""
    var tripUpdatesURL = ""
    var vehiclePositionsURL = ""
    var headerName = ""
    var headerValue = ""

    /// Each problem, by field, in words for riders.
    var errors: [Field: String] {
        var errors: [Field: String] = [:]
        if trimmed(staticURL).isEmpty {
            errors[.staticURL] = "Paste the link to your agency’s GTFS .zip file."
        } else if !isWebAddress(staticURL) {
            errors[.staticURL] = Self.notALink
        }
        for (field, link) in [(Field.tripUpdatesURL, tripUpdatesURL), (.vehiclePositionsURL, vehiclePositionsURL)]
        where !trimmed(link).isEmpty && !isWebAddress(link) {
            errors[field] = Self.notALink
        }
        switch (trimmed(headerName).isEmpty, trimmed(headerValue).isEmpty) {
        case (false, true): errors[.headerValue] = "Add the key, or clear its name."
        case (true, false): errors[.headerName] = "Add the key’s name, such as x-api-key."
        default: break
        }
        return errors
    }

    /// The feeds to set up, once the form has no errors.
    var config: FeedConfig? {
        guard errors.isEmpty else { return nil }
        let optional = { (link: String) in trimmed(link).isEmpty ? nil : trimmed(link) }
        let headers = trimmed(headerName).isEmpty
            ? []
            : [Header(name: trimmed(headerName), value: trimmed(headerValue))]
        return FeedConfig(
            staticUrl: trimmed(staticURL),
            tripUpdatesUrl: optional(tripUpdatesURL),
            vehiclePositionsUrl: optional(vehiclePositionsURL),
            headers: headers
        )
    }

    private static let notALink = "Links start with https:// or http://."

    private func trimmed(_ text: String) -> String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func isWebAddress(_ text: String) -> Bool {
        guard let url = URL(string: trimmed(text)), let scheme = url.scheme?.lowercased() else { return false }
        return (scheme == "https" || scheme == "http") && url.host() != nil
    }
}
