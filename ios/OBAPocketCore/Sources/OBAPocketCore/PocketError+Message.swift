import Foundation

extension PocketError: LocalizedError {
    /// What went wrong, written for riders in English: show `problem` in
    /// the rider's language instead.
    public var message: String { riderMessage(error: self) }

    public var errorDescription: String? { message }

    /// What went wrong, with the details a translated message needs.
    public var problem: RiderProblem {
        switch self {
        case .NotSetUp: .notSetUp
        case .Offline: .offline
        case let .ServerError(status): .serverError(status: Int(status))
        case let .InvalidUrl(url): .invalidURL(url)
        case let .InvalidHeader(name): .invalidHeader(name)
        case .NotAGtfsZip: .notAGTFSZip
        case let .BadSchedule(detail): .badSchedule(detail)
        case let .UnknownStop(stopId): .unknownStop(stopId)
        case .Canceled: .canceled
        case let .Storage(detail): .storage(detail)
        }
    }
}

extension RealtimeProblem {
    /// Why real-time is unavailable, as a problem to tell the rider.
    public var problem: RiderProblem {
        switch self {
        case .unreadable: .realtimeUnreadable
        case .offline: .offline
        case let .serverError(status): .serverError(status: Int(status))
        case let .invalidUrl(url): .invalidURL(url)
        case let .invalidHeader(name): .invalidHeader(name)
        }
    }
}

/// A problem the core reports (an error, or why real-time is unavailable),
/// with the details a message in the rider's language needs.
public enum RiderProblem: Equatable, Sendable {
    case notSetUp
    case offline
    case serverError(status: Int)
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
}
