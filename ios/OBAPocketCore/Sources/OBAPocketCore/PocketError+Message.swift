import Foundation

extension PocketError: LocalizedError {
    /// What went wrong, written for riders in English: show `problem` in
    /// the rider's language instead.
    public var message: String {
        switch self {
        case let .NotSetUp(message), let .Offline(message), let .ServerError(message),
             let .InvalidUrl(message), let .InvalidHeader(message), let .NotAGtfsZip(message), let .BadSchedule(message),
             let .UnknownStop(message), let .Canceled(message), let .Storage(message):
            return message
        }
    }

    public var errorDescription: String? { message }

    /// What went wrong, with the details a translated message needs.
    public var problem: RiderProblem {
        switch self {
        case .NotSetUp: .notSetUp
        case .Offline: .offline
        case .NotAGtfsZip: .notAGTFSZip
        case .Canceled: .canceled
        case let .ServerError(message): .serverError(status: RiderProblem.httpStatus(in: message))
        // The rest carry details in their text.
        case .InvalidUrl, .InvalidHeader, .UnknownStop, .BadSchedule, .Storage: RiderProblem(message: message)
        }
    }
}

/// A problem the core reports, as data rather than English. The core's
/// errors (and a real-time feed's `unavailable` reason) reach Swift only as
/// English text, so this recognises each of its messages.
public enum RiderProblem: Equatable, Sendable {
    case notSetUp
    case offline
    /// `status` is nil if the message didn't say.
    case serverError(status: Int?)
    case invalidURL(String)
    /// A custom header (its name here) HTTP can't carry.
    case invalidHeader(String)
    case notAGTFSZip
    /// `detail` is the schedule's own (English) complaint.
    case badSchedule(String)
    case unknownStop(String)
    case canceled
    /// `detail` is the system's (English) complaint.
    case storage(String)
    /// The real-time feed downloaded but couldn't be decoded.
    case realtimeUnreadable
    /// A message this version doesn't know: show it as is.
    case other(String)

    /// Recognises one of the core's rider messages, such as a real-time
    /// feed's `unavailable` reason (an error's message, or that the feed
    /// couldn't be read).
    public init(message: String) {
        func starts(_ prefix: String) -> Bool { message.hasPrefix(prefix) }
        if starts("OneBusAway Pocket isn't set up yet") {
            self = .notSetUp
        } else if starts("Couldn't connect.") {
            self = .offline
        } else if starts("The server answered with an error") {
            self = .serverError(status: Self.httpStatus(in: message))
        } else if starts("\u{201c}"), let close = message.range(of: "\u{201d} isn't a web address", options: .backwards) {
            // The last closing quote: the link itself may contain one.
            let url = String(message[message.index(after: message.startIndex)..<close.lowerBound])
            self = .invalidURL(url)
        } else if starts("The header \u{201c}"),
                  let name = Self.between("The header \u{201c}", "\u{201d} can't be sent", in: message) {
            self = .invalidHeader(name)
        } else if starts("That link didn't download a GTFS schedule") {
            self = .notAGTFSZip
        } else if starts("The agency's schedule couldn't be read: "), let detail = Self.detail(after: "read: ", in: message) {
            self = .badSchedule(detail)
        } else if starts("Stop "), let id = Self.between("Stop ", " isn't in this agency's schedule", in: message) {
            self = .unknownStop(id)
        } else if starts("Setup was canceled") {
            self = .canceled
        } else if starts("Couldn't save to this device: "), let detail = Self.detail(after: "device: ", in: message) {
            self = .storage(detail)
        } else if starts("The real-time feed couldn't be read") {
            self = .realtimeUnreadable
        } else {
            self = .other(message)
        }
    }

    static func httpStatus(in message: String) -> Int? {
        guard let match = message.firstMatch(of: /HTTP (\d{3})/) else { return nil }
        return Int(match.1)
    }

    static func between(_ start: String, _ end: String, in message: String) -> String? {
        guard let open = message.range(of: start),
              let close = message.range(of: end, range: open.upperBound..<message.endIndex)
        else { return nil }
        return String(message[open.upperBound..<close.lowerBound])
    }

    /// The text after `marker`, without the sentence's closing full stop.
    static func detail(after marker: String, in message: String) -> String? {
        guard let start = message.range(of: marker) else { return nil }
        var detail = message[start.upperBound...]
        if detail.hasSuffix(".") { detail.removeLast() }
        return String(detail)
    }
}
