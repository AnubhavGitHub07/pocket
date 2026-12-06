import Foundation
import OBAPocketCore
import Testing
@testable import OBAPocket

/// What the app tells the widget, and the widget's links into the app.
@MainActor
struct AppModelWidgetTests {
    let service = FakePocketService(stops: [pike, fourth])
    let reloads = Counter()
    let saved: SavedStops

    /// Wired as the app wires them: saved stops tell the widget too.
    init() {
        saved = SavedStops(defaults: .ephemeral(), onChange: { [reloads] in _ = reloads.increment() })
    }

    func app() -> AppModel {
        AppModel(
            service: service, savedStops: saved, sleep: noSleep, now: { Date(unixTime: evening) }, locale: us,
            reloadWidgets: { [reloads] in _ = reloads.increment() }
        )
    }

    @Test func aFinishedSetupReloadsTheWidget() async {
        let app = app()
        await app.start()
        app.trySeattle()
        await app.setupTask?.value
        #expect(reloads.count == 1)
    }

    @Test func aFailedSetupDoesNot() async {
        service.setupScript.withLock { $0 = { _, _ in throw PocketError.Offline(detail: "offline") } }
        let app = app()
        await app.start()
        app.trySeattle()
        await app.setupTask?.value
        #expect(reloads.count == 0)
    }

    @Test func updateNowReloadsTheWidget() async throws {
        service.state.withLock {
            $0.setUp = true
            $0.savedConfig = seattlePreset()
        }
        let app = app()
        await app.start()
        app.openSettings()
        let settings = try #require(app.settings)
        await settings.updateNow()
        #expect(reloads.count == 1)
    }

    @Test func changeAgencyReloadsTheWidget() async {
        service.state.withLock { $0.setUp = true }
        let app = app()
        await app.start()
        await app.changeAgency()
        #expect(reloads.count == 1)
    }

    @Test func changeAgencyWithSavedStopsReloadsTheWidgetOnce() async {
        // Each reload costs the widget a real-time fetch.
        service.state.withLock { $0.setUp = true }
        saved.toggle("431")
        let app = app()
        await app.start()
        let before = reloads.count
        await app.changeAgency()
        #expect(reloads.count == before + 1)
    }

    @Test func aStartOverThatFailsBeforeDeletingAnythingStaysPut() async {
        service.state.withLock { $0.setUp = true }
        saved.toggle("431")
        let app = app()
        await app.start()
        let before = reloads.count
        service.state.withLock { $0.failure = .Storage(detail: "disk full") }
        await app.changeAgency()
        #expect(app.screen == .map)
        #expect(app.problem == "Couldn’t save to this device: disk full.")
        #expect(saved.ids == ["431"])
        #expect(reloads.count == before + 1)
    }

    @Test func aStartOverThatFailsPartwayStillStartsOver() async {
        // Some files gone, so not set up any more: the map can't work, so
        // finish starting over rather than stay on it.
        service.state.withLock { $0.setUp = true }
        saved.toggle("431")
        let app = app()
        await app.start()
        service.state.withLock {
            $0.failure = .Storage(detail: "couldn't delete")
            $0.setUp = false
        }
        let before = reloads.count
        await app.changeAgency()
        #expect(app.screen == .welcome)
        #expect(app.map == nil)
        #expect(saved.ids.isEmpty)
        #expect(reloads.count > before)
    }

    @Test func undoingASetupThatFinishedDespiteCancelReloadsTheWidget() async {
        let app = app()
        await app.start()
        app.trySeattle()
        await app.setupTask?.value
        app.cancelSetup()
        await app.cleanupTask?.value
        #expect(service.state.withLock { $0.resets } == 1)
        #expect(reloads.count == 2)
    }

    @Test func aWidgetLinkSelectsItsStopOnTheMap() async {
        service.state.withLock { $0.setUp = true }
        let app = app()
        await app.start()
        app.openSettings()
        app.showsWantMore = true
        await app.open(PocketLink.stop("1108"))
        #expect(app.map?.selected?.id == "1108")
        #expect(app.settings == nil)
        #expect(!app.showsWantMore)
    }

    @Test func aLinkThatOpensTheAppSelectsItsStopOnceTheMapShows() async {
        service.state.withLock { $0.setUp = true }
        let app = app()
        await app.open(PocketLink.stop("431"))
        await app.start()
        #expect(app.map?.selected?.id == "431")
    }

    @Test func aLinkBeforeSetupIsIgnored() async throws {
        let app = app()
        await app.start()
        await app.open(PocketLink.stop("431"))
        #expect(app.screen == .welcome)
        await app.open(try #require(URL(string: "https://example.org")))
        #expect(app.screen == .welcome)
    }
}
