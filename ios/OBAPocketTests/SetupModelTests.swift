import Foundation
import OBAPocketCore
import Testing
@testable import OBAPocket

@MainActor
struct SetupModelTests {
    let service = FakePocketService()

    func model(_ config: FeedConfig = seattlePreset()) -> SetupModel {
        SetupModel(config: config, service: service, locale: us)
    }

    // MARK: Leaving the app

    @Test func aSetupThatFailsAfterIOSSuspendedItStartsAgain() async {
        let background = FakeBackgroundTime()
        let attempts = Counter()
        service.setupScript.withLock { $0 = { _, _ in
            if attempts.increment() == 1 {
                await background.expire()
                throw PocketError.Offline(detail: "The network connection was lost.")
            }
            return FakePocketService.status()
        } }
        let setup = SetupModel(config: seattlePreset(), service: service, locale: us, backgroundTime: background.time)
        await setup.run()
        #expect(setup.phase == .finished)
        #expect(attempts.count == 2)
        #expect(background.begun == 2)
        #expect(background.ended == 2)
    }

    @Test func aFailureWithoutASuspensionIsAFailure() async {
        let background = FakeBackgroundTime()
        service.setupScript.withLock { $0 = { _, _ in throw PocketError.Offline(detail: "down") } }
        let setup = SetupModel(config: seattlePreset(), service: service, locale: us, backgroundTime: background.time)
        await setup.run()
        #expect(service.state.withLock { $0.setupConfigs.count } == 1)
        guard case .failed = setup.phase else {
            Issue.record("\(setup.phase)")
            return
        }
        #expect(background.ended == 1)
    }

    @Test func aFeedProblemAfterASuspensionIsStillAFailure() async {
        let background = FakeBackgroundTime()
        service.setupScript.withLock { $0 = { _, _ in
            await background.expire()
            throw PocketError.ServerError(status: 404)
        } }
        let setup = SetupModel(config: seattlePreset(), service: service, locale: us, backgroundTime: background.time)
        await setup.run()
        #expect(service.state.withLock { $0.setupConfigs.count } == 1)
        guard case .failed = setup.phase else {
            Issue.record("\(setup.phase)")
            return
        }
    }

    @Test func suspendedOverAndOverItGivesUp() async {
        let background = FakeBackgroundTime()
        service.setupScript.withLock { $0 = { _, _ in
            await background.expire()
            throw PocketError.Offline(detail: "down")
        } }
        let setup = SetupModel(config: seattlePreset(), service: service, locale: us, backgroundTime: background.time)
        await setup.run()
        #expect(service.state.withLock { $0.setupConfigs.count } == 1 + SetupModel.retriesAfterSuspension)
        guard case .failed = setup.phase else {
            Issue.record("\(setup.phase)")
            return
        }
    }

    @Test func startsWithEveryStepWaiting() {
        let setup = model()
        #expect(setup.steps.map(\.title) == ["Downloading the schedule", "Building the stop map", "Checking real-time"])
        #expect(setup.steps.allSatisfy { $0.state == .waiting })
        #expect(setup.phase == .running)
    }

    @Test func downloadingShowsMegabytesAndAFraction() {
        let setup = model()
        setup.apply(.downloading(bytes: 4_200_000, totalBytes: 10_800_000))
        let download = setup.steps[0].state
        guard case let .active(detail, fraction?) = download else {
            Issue.record("\(download)")
            return
        }
        #expect(detail == "4.2 MB of 10.8 MB")
        #expect(abs(fraction - 4.2 / 10.8) < 0.001)
        #expect(setup.steps[1].state == .waiting)
    }

    @Test func downloadingWithoutATotalHasNoFraction() {
        let setup = model()
        setup.apply(.downloading(bytes: 3_000_000, totalBytes: nil))
        #expect(setup.steps[0].state == .active(detail: "3 MB", fraction: nil))
    }

    @Test func aDownloadStartsAtANumberNotAWord() {
        let setup = model()
        setup.apply(.downloading(bytes: 0, totalBytes: 10_800_000))
        guard case let .active(detail, _) = setup.steps[0].state else {
            Issue.record("\(setup.steps[0].state)")
            return
        }
        #expect(!detail.localizedCaseInsensitiveContains("zero"))
        #expect(detail.hasSuffix("of 10.8 MB"))
    }

    @Test func buildingFinishesTheDownload() {
        let setup = model()
        setup.apply(.downloading(bytes: 10_800_000, totalBytes: 10_800_000))
        setup.apply(.building(fraction: 0.25))
        #expect(setup.steps[0].state == .done(detail: "10.8 MB downloaded"))
        #expect(setup.steps[1].state == .active(detail: "Placing stops on the map", fraction: 0.25))
    }

    @Test func builtCountsTheStops() {
        let setup = model()
        setup.apply(.building(fraction: 1))
        setup.apply(.built(stops: 6268))
        #expect(setup.steps[1].state == .done(detail: "6,268 stops"))
    }

    @Test func realtimeStates() {
        let setup = model()
        setup.apply(.built(stops: 10))
        setup.apply(.checkingRealtime)
        #expect(setup.steps[2].state == .active(detail: "Contacting the trip updates feed", fraction: nil))
        setup.apply(.realtimeChecked(status: .available))
        #expect(setup.steps[2].state == .done(detail: "Live updates are coming in"))

        setup.apply(.realtimeChecked(status: .unavailable(reason: .unreadable)))
        #expect(setup.steps[2].state == .unavailable(detail: "The real-time feed couldn’t be read."))

        setup.apply(.realtimeChecked(status: .notConfigured))
        #expect(setup.steps[2].state == .skipped(detail: "No real-time link, so times will come from the schedule"))
    }

    @Test func runsSetupToTheEnd() async {
        let setup = model()
        await setup.run()
        #expect(setup.phase == .finished)
        #expect(setup.steps.map(\.state) == [
            .done(detail: "10.8 MB downloaded"),
            .done(detail: "6,268 stops"),
            .done(detail: "Live updates are coming in"),
        ])
        #expect(service.state.withLock { $0.setupConfigs } == [seattlePreset()])
    }

    @Test func failuresAreShownInRiderLanguage() async {
        service.setupScript.withLock {
            $0 = { _, report in
                report(.downloading(bytes: 0, totalBytes: nil))
                throw PocketError.Offline(detail: "Couldn't connect. Check your internet connection and try again.")
            }
        }
        let setup = model()
        await setup.run()
        #expect(setup.phase == .failed(message: "Couldn’t connect. Check your internet connection and try again."))
    }

    @Test func unexpectedErrorsGetAGenericMessage() {
        struct Weird: Error {}
        #expect(riderMessage(for: Weird()) == "Something went wrong. Try again.")
        #expect(riderMessage(for: PocketError.NotAGtfsZip) == "That link didn’t download a GTFS schedule. Check that it points to the agency’s GTFS .zip file.")
    }

    @Test func tryAgainStartsOver() async {
        service.setupScript.withLock {
            $0 = { _, _ in throw PocketError.ServerError(status: 500) }
        }
        let setup = model()
        await setup.run()
        #expect(setup.phase == .failed(message: "The server answered with an error (HTTP 500). Check the link and try again."))
        service.setupScript.withLock {
            $0 = { _, report in
                report(.built(stops: 1))
                report(.realtimeChecked(status: .notConfigured))
                return FakePocketService.status()
            }
        }
        await setup.run()
        #expect(setup.phase == .finished)
        #expect(setup.steps[0].state == .done(detail: "Downloaded"))
    }

    @Test func cancelStopsSetupAndIgnoresItsError() async {
        let started = AsyncStream<Void>.makeStream()
        service.setupScript.withLock {
            $0 = { [service] _, report in
                report(.downloading(bytes: 100, totalBytes: 1000))
                started.continuation.yield()
                while service.cancels == 0 { await Task.yield() }
                throw PocketError.Canceled
            }
        }
        let setup = model()
        let run = Task { await setup.run() }
        for await _ in started.stream { break }
        setup.cancel()
        await run.value
        #expect(service.cancels == 1)
        #expect(setup.phase == .canceled)
    }

    @Test func canceledBeforeItBeganNeverStarts() async {
        let setup = model()
        setup.cancel()
        await setup.run()
        #expect(setup.phase == .canceled)
        #expect(service.state.withLock { $0.setupConfigs }.isEmpty)
    }

    @Test func cancelIsOnlyOfferedUntilTheMapIsBuilt() {
        let setup = model()
        #expect(setup.canCancel)
        setup.apply(.building(fraction: 0.9))
        #expect(setup.canCancel)
        setup.apply(.built(stops: 10))
        #expect(!setup.canCancel)
        setup.cancel()
        #expect(setup.phase == .running)
        #expect(service.cancels == 0)
    }

    @Test func voiceOverHearsEachStepStartNotEveryPercent() {
        let setup = model()
        #expect(setup.announcement == nil)
        setup.apply(.downloading(bytes: 1_000_000, totalBytes: 10_000_000))
        #expect(setup.announcement?.text == "Downloading the schedule")
        #expect(setup.announcement?.priority == .normal)
        let first = setup.announcement
        setup.apply(.downloading(bytes: 5_000_000, totalBytes: 10_000_000))
        #expect(setup.announcement == first)
        setup.apply(.building(fraction: 0.1))
        #expect(setup.announcement?.text == "Building the stop map")
        let building = setup.announcement
        setup.apply(.building(fraction: 0.6))
        #expect(setup.announcement == building)
        setup.apply(.built(stops: 10))
        setup.apply(.checkingRealtime)
        #expect(setup.announcement?.text == "Checking real-time")
    }

    @Test func voiceOverHearsTheMapIsReady() async {
        let setup = model()
        await setup.run()
        #expect(setup.announcement?.text == "Your map is ready.")
        // Not cut off by anything said after it.
        #expect(setup.announcement?.priority == .high)
    }

    @Test func voiceOverHearsWhySetupFailed() async {
        service.setupScript.withLock { $0 = { _, _ in throw PocketError.NotAGtfsZip } }
        let setup = model()
        await setup.run()
        #expect(setup.announcement?.text == "That link didn’t download a GTFS schedule. Check that it points to the agency’s GTFS .zip file.")
        #expect(setup.announcement?.priority == .high)
    }

    @Test func coreMessagesAreTranslated() {
        let japanese = Locale(identifier: "ja_JP")
        let english = riderMessage(for: PocketError.Offline(detail: "Couldn't connect."), locale: us)
        let translated = riderMessage(for: PocketError.Offline(detail: "Couldn't connect."), locale: japanese)
        #expect(english == "Couldn’t connect. Check your internet connection and try again.")
        #expect(translated != english)
        #expect(!translated.contains("connect"))
        // Details the core gives survive translation.
        let stop = riderMessage(for: PocketError.UnknownStop(stopId: "431"), locale: japanese)
        #expect(stop.contains("431"))
        #expect(realtimeProblem(.unreadable, locale: japanese) != "The real-time feed couldn’t be read.")
    }

    @Test func setupReadsInTheRidersLanguage() {
        let setup = SetupModel(config: seattlePreset(), service: service, locale: Locale(identifier: "ar_EG"))
        setup.apply(.built(stops: 6268))
        guard case let .done(detail) = setup.steps[1].state else {
            Issue.record("\(setup.steps[1].state)")
            return
        }
        #expect(detail.contains("٦٬٢٦٨"))
        #expect(!setup.steps[0].title.contains("Downloading"))
    }

    @Test func kickerNamesTheAgency() {
        #expect(model().kicker == "King County Metro · Seattle")
        let custom = FeedConfig(staticUrl: "https://feeds.example.org/gtfs.zip", tripUpdatesUrl: nil, headers: [])
        #expect(model(custom).kicker == "feeds.example.org")
    }
}

/// Background time the tests run out by hand.
@MainActor
final class FakeBackgroundTime {
    private(set) var begun = 0
    private(set) var ended = 0
    private var expired: (@MainActor () -> Void)?

    var time: BackgroundTime {
        { [self] expired in
            begun += 1
            self.expired = expired
            return { [self] in ended += 1 }
        }
    }

    /// iOS is about to suspend the app.
    func expire() { expired?() }
}
