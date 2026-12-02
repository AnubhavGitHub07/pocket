import Foundation
import OBAPocketCore

/// "Your Agency's Feeds": the links a rider pastes, and what's wrong with
/// them.
struct FeedForm: Equatable {
    /// In the form's order.
    enum Field: CaseIterable {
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
            errors[.staticURL] = String(localized: "Paste the link to your agency’s GTFS .zip file.", comment: "Feed form: the schedule link, which is required, was left empty.")
        } else if !isWebAddress(staticURL) {
            errors[.staticURL] = Self.notALink
        }
        for (field, link) in [(Field.tripUpdatesURL, tripUpdatesURL), (.vehiclePositionsURL, vehiclePositionsURL)]
        where !trimmed(link).isEmpty && !isWebAddress(link) {
            errors[field] = Self.notALink
        }
        switch (trimmed(headerName).isEmpty, trimmed(headerValue).isEmpty) {
        case (false, true):
            errors[.headerValue] = String(localized: "Add the key, or clear its name.", comment: "Feed form: an API key’s name was entered without the key itself.")
        case (true, false):
            errors[.headerName] = String(localized: "Add the key’s name, such as x-api-key.", comment: "Feed form: an API key was entered without its header name. Keep “x-api-key” as is.")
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

    private static var notALink: String {
        String(localized: "Links start with https:// or http://.", comment: "Feed form: what was entered isn’t a web link.")
    }

    private func trimmed(_ text: String) -> String {
        text.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private func isWebAddress(_ text: String) -> Bool {
        guard let url = URL(string: trimmed(text)), let scheme = url.scheme?.lowercased() else { return false }
        return (scheme == "https" || scheme == "http") && url.host() != nil
    }
}
