import Foundation

/// Links into the app, such as the widget's: `obapocket://stop?id=431`
/// opens the map on stop 431. The scheme is registered in Info.plist.
enum PocketLink {
    static let scheme = "obapocket"

    /// Opens the map with `stopID` selected.
    static func stop(_ stopID: String) -> URL {
        var components = URLComponents()
        components.scheme = scheme
        components.host = "stop"
        components.queryItems = [URLQueryItem(name: "id", value: stopID)]
        // Every part is set, so there is always a URL.
        return components.url!
    }

    /// The stop a `stop(_:)` link opens, or nil for any other link.
    static func stopID(in url: URL) -> String? {
        guard let components = URLComponents(url: url, resolvingAgainstBaseURL: false),
              components.scheme == scheme, components.host == "stop",
              let id = components.queryItems?.first(where: { $0.name == "id" })?.value,
              !id.isEmpty
        else { return nil }
        return id
    }
}
