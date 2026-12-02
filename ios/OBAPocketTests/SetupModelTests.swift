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
        #expect(detail == "4.2 of 10.8 MB")
        #expect(abs(fraction - 4.2 / 10.8) < 0.001)
        #expect(setup.steps[1].state == .waiting)
    }

    @Test func downloadingWithoutATotalHasNoFraction() {
        let setup = model()
        setup.apply(.downloading(bytes: 3_000_000, totalBytes: nil))
        #expect(setup.steps[0].state == .active(detail: "3.0 MB", fraction: nil))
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

        setup.apply(.realtimeChecked(status: .unavailable(message: "The real-time feed didn't answer.")))
        #expect(setup.steps[2].state == .unavailable(detail: "The real-time feed didn't answer."))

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
                throw PocketError.Offline(message: "Couldn't connect. Check your internet connection and try again.")
            }
        }
        let setup = model()
        await setup.run()
        #expect(setup.phase == .failed(message: "Couldn't connect. Check your internet connection and try again."))
    }

    @Test func unexpectedErrorsGetAGenericMessage() {
        struct Weird: Error {}
        #expect(riderMessage(for: Weird()) == "Something went wrong. Try again.")
        #expect(riderMessage(for: PocketError.NotAGtfsZip(message: "Not a schedule.")) == "Not a schedule.")
    }

    @Test func tryAgainStartsOver() async {
        service.setupScript.withLock {
            $0 = { _, _ in throw PocketError.ServerError(message: "Server error.") }
        }
        let setup = model()
        await setup.run()
        #expect(setup.phase == .failed(message: "Server error."))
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
                throw PocketError.Canceled(message: "Setup was canceled.")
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

    @Test func kickerNamesTheAgency() {
        #expect(model().kicker == "King County Metro · Seattle")
        let custom = FeedConfig(staticUrl: "https://feeds.example.org/gtfs.zip", tripUpdatesUrl: nil, vehiclePositionsUrl: nil, headers: [])
        #expect(model(custom).kicker == "feeds.example.org")
    }
}
