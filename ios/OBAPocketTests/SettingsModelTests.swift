import Foundation
import OBAPocketCore
import Testing
@testable import OBAPocket

@MainActor
struct SettingsModelTests {
    let service = FakePocketService(setUp: true)

    func settings() -> SettingsModel {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = seattle
        return SettingsModel(service: service, now: { Date(unixTime: evening) }, locale: us, calendar: calendar)
    }

    @Test func showsTheFeed() async {
        let settings = settings()
        await settings.load()
        #expect(settings.agencyName == "King County Metro")
        #expect(settings.realtimeLine == "Real-time working · fetched 12 seconds ago")
        let updated = ArrivalFormatter(timeZone: seattle, locale: us).time(evening - 3600)
        #expect(settings.scheduleLine == "Updated today, \(updated)")
        #expect(settings.storage == "51.3 MB")
    }

    @Test func realtimeLines() async {
        let settings = settings()
        service.state.withLock { $0.feedStatus.lastRealtime = RealtimeCheck(checkedAt: evening - 120, status: .unavailable(reason: .serverError(status: 503))) }
        await settings.load()
        // Two sentences: the problem is one already.
        #expect(settings.realtimeLine == "The server answered with an error (HTTP 503). Check the link and try again. Checked 2 minutes ago.")
        service.state.withLock { $0.feedStatus.lastRealtime = RealtimeCheck(checkedAt: evening, status: .notConfigured) }
        await settings.load()
        #expect(settings.realtimeLine == "No real-time: times come from the schedule")
        service.state.withLock { $0.feedStatus.lastRealtime = nil }
        await settings.load()
        #expect(settings.realtimeLine == "Real-time not checked yet")
    }

    @Test func theFetchTimeKeepsCountingWhileSettingsIsOpen() async {
        var clock = Date(unixTime: evening)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = seattle
        let settings = SettingsModel(service: service, now: { clock }, locale: us, calendar: calendar)
        await settings.load()
        #expect(settings.realtimeLine == "Real-time working · fetched 12 seconds ago")
        clock += 60
        #expect(settings.realtimeLine == "Real-time working · fetched 1 minute ago")
    }

    @Test func aFetchThisMomentIsJustNow() async {
        let settings = settings()
        // Even a moment ahead of the phone's clock.
        service.state.withLock { $0.feedStatus.lastRealtime = RealtimeCheck(checkedAt: evening + 1, status: .available) }
        await settings.load()
        #expect(settings.realtimeLine == "Real-time working · fetched just now")
    }

    @Test func olderSchedulesShowTheirDate() async {
        service.state.withLock { $0.feedStatus.importedAt = evening - 86_400 }
        let settings = settings()
        await settings.load()
        #expect(settings.scheduleLine.hasPrefix("Updated yesterday, "))
        service.state.withLock { $0.feedStatus.importedAt = evening - 10 * 86_400 }
        await settings.load()
        #expect(settings.scheduleLine.hasPrefix("Updated Nov 21"))
    }

    @Test func agencyWithoutANameFallsBackToTheFeedsHost() async {
        service.state.withLock { $0.feedStatus.agencyName = nil }
        let settings = settings()
        await settings.load()
        #expect(settings.agencyName == "metro.kingcounty.gov")
    }

    @Test func updateNowRunsSetupWithTheSavedLinksAndShowsProgress() async {
        service.state.withLock { $0.savedConfig = seattlePreset() }
        let settings = settings()
        await settings.load()
        await settings.updateNow()
        #expect(service.state.withLock { $0.setupConfigs } == [seattlePreset()])
        #expect(settings.updateStatus == nil)
        #expect(!settings.isUpdating)
    }

    @Test func updateProgressReadsLikeTheSetupSteps() {
        let setup = SetupModel(config: seattlePreset(), service: service, locale: us)
        #expect(setup.statusLine == "Starting…")
        setup.apply(.downloading(bytes: 4_200_000, totalBytes: 10_800_000))
        #expect(setup.statusLine == "Downloading the schedule · 4.2 MB of 10.8 MB")
        setup.apply(.building(fraction: 0.4))
        #expect(setup.statusLine == "Building the stop map · 40%")
    }

    @Test func aFailedUpdateSaysWhy() async {
        service.state.withLock { $0.savedConfig = seattlePreset() }
        service.setupScript.withLock { $0 = { _, _ in throw PocketError.Offline(detail: "Couldn't connect.") } }
        let settings = settings()
        await settings.updateNow()
        #expect(settings.updateStatus == "Couldn’t connect. Check your internet connection and try again.")
    }

    @Test func aReloadThatFailsLikeTheUpdateIsntSaidTwice() async {
        service.state.withLock { $0.savedConfig = seattlePreset() }
        service.setupScript.withLock { [service] in
            $0 = { _, _ in
                service.state.withLock { $0.failure = .Offline(detail: "down") }
                throw PocketError.Offline(detail: "down")
            }
        }
        let settings = settings()
        await settings.updateNow()
        #expect(settings.announcement?.text == "Couldn’t connect. Check your internet connection and try again.")
        #expect(settings.problem == settings.updateFailure)
        #expect(settings.problemAnnouncement == nil)
    }

    @Test func aReloadThatFailsAfterTheMapIsReadyDoesntCutItOff() async {
        service.state.withLock { $0.savedConfig = seattlePreset() }
        let settings = settings()
        settings.onUpdated = { [service] in service.state.withLock { $0.failure = .Offline(detail: "down") } }
        await settings.updateNow()
        #expect(settings.announcement?.text == "Your map is ready.")
        #expect(settings.problemAnnouncement?.priority == .low)
    }
}
