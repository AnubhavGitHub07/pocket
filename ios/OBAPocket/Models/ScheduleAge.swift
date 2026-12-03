import Foundation
import OBAPocketCore

/// How old the downloaded schedule is: whether to download a new one, and
/// whether it has run out (its last day of service is past), when its times
/// are surely wrong. Agencies publish new schedules often, and live updates
/// for trips the old one doesn't have are dropped, so buses vanish.
struct ScheduleAge {
    /// Download a new schedule once the old one is this old.
    static let updateAfter: TimeInterval = 7 * 86_400
    /// …or this close to its last day of service.
    static let updateBeforeEnd: TimeInterval = 2 * 86_400
    /// But not for its last day if it was downloaded this recently: an
    /// agency still serving a schedule that has run out would otherwise be
    /// downloaded again every hour (and on each launch).
    static let retryEndedAfter: TimeInterval = 86_400

    let lastServiceDate: Int64?
    let importedAt: Date
    let now: Date
    /// The agency's calendar: service days are its days.
    let calendar: Calendar

    init(status: FeedStatus, now: Date) {
        lastServiceDate = status.lastServiceDate
        importedAt = Date(unixTime: status.importedAt)
        self.now = now
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = status.timeZone
        self.calendar = calendar
    }

    /// The last day of service is past.
    var hasEnded: Bool {
        guard let lastServiceDate else { return false }
        return lastServiceDate < Self.dateKey(now, in: calendar)
    }

    /// A week old, or about to run out (and not downloaded today).
    var needsUpdate: Bool {
        let age = now.timeIntervalSince(importedAt)
        if age >= Self.updateAfter { return true }
        guard let lastServiceDate, age >= Self.retryEndedAfter else { return false }
        return lastServiceDate <= Self.dateKey(now.addingTimeInterval(Self.updateBeforeEnd), in: calendar)
    }

    /// The last day of service, at noon in the agency's time zone (so it
    /// formats as the same day anywhere near it).
    var lastServiceDay: Date? {
        guard let lastServiceDate else { return nil }
        let components = DateComponents(
            year: Int(lastServiceDate / 10_000),
            month: Int(lastServiceDate / 100 % 100),
            day: Int(lastServiceDate % 100),
            hour: 12
        )
        return calendar.date(from: components)
    }

    /// The day `date` falls on in `calendar`, as `YYYYMMDD` (how the core
    /// gives dates).
    static func dateKey(_ date: Date, in calendar: Calendar) -> Int64 {
        let day = calendar.dateComponents([.year, .month, .day], from: date)
        return Int64(day.year! * 10_000 + day.month! * 100 + day.day!)
    }
}
