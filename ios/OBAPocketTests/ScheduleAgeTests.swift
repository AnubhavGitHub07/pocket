import Foundation
import OBAPocketCore
import Testing
@testable import OBAPocket

/// `evening` is 8:52 PM on Dec 1, 2026 in Seattle: already Dec 2 in UTC.
struct ScheduleAgeTests {
    func age(importedDaysAgo days: Double = 1, lastServiceDate: Int64? = 20270301) -> ScheduleAge {
        var status = FakePocketService.status()
        status.importedAt = evening - Int64(days * 86_400)
        status.lastServiceDate = lastServiceDate
        return ScheduleAge(status: status, now: Date(unixTime: evening))
    }

    @Test func aFreshScheduleWithMonthsLeftIsLeftAlone() {
        #expect(!age().needsUpdate)
        #expect(!age().hasEnded)
    }

    @Test func aWeekOldScheduleUpdates() {
        #expect(!age(importedDaysAgo: 6.9).needsUpdate)
        #expect(age(importedDaysAgo: 7).needsUpdate)
    }

    @Test func aScheduleTwoDaysFromItsLastDayUpdates() {
        #expect(age(lastServiceDate: 20261203).needsUpdate)
        #expect(!age(lastServiceDate: 20261204).needsUpdate)
    }

    @Test func oneThatRanOutIsDownloadedAgainAtMostDaily() {
        // The agency still serves a schedule that has run out.
        #expect(!age(importedDaysAgo: 0.5, lastServiceDate: 20261130).needsUpdate)
        #expect(age(importedDaysAgo: 0.5, lastServiceDate: 20261130).hasEnded)
        #expect(age(importedDaysAgo: 1, lastServiceDate: 20261130).needsUpdate)
    }

    @Test func itRunsOutAfterItsLastDayInTheAgencysTimeZone() {
        // Dec 1 is still today in Seattle.
        #expect(!age(lastServiceDate: 20261201).hasEnded)
        #expect(age(lastServiceDate: 20261130).hasEnded)
    }

    @Test func withoutALastDayOnlyItsAgeCounts() {
        #expect(!age(lastServiceDate: nil).needsUpdate)
        #expect(!age(lastServiceDate: nil).hasEnded)
        #expect(age(importedDaysAgo: 30, lastServiceDate: nil).needsUpdate)
    }

    @Test func theLastDayIsThatDayInTheAgencysTimeZone() throws {
        let day = try #require(age(lastServiceDate: 20261130).lastServiceDay)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = seattle
        #expect(calendar.dateComponents([.year, .month, .day], from: day) == DateComponents(year: 2026, month: 11, day: 30))
    }
}
