import Foundation

extension PocketError: LocalizedError {
    /// What went wrong, written for riders: show it as is.
    public var message: String {
        switch self {
        case let .NotSetUp(message), let .Offline(message), let .ServerError(message),
             let .InvalidUrl(message), let .InvalidHeader(message), let .NotAGtfsZip(message), let .BadSchedule(message),
             let .UnknownStop(message), let .Canceled(message), let .Storage(message):
            return message
        }
    }

    public var errorDescription: String? { message }
}
