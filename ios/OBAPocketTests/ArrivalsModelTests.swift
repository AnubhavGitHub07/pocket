import Foundation
import OBAPocketCore
import Testing
@testable import OBAPocket

@MainActor
struct ArrivalsModelTests {
    let service = FakePocketService(stops: [pike, fourth], setUp: true)
    let saved = SavedStops(defaults: .ephemeral())
    let formatter = ArrivalFormatter(timeZone: seattle, locale: us)

    init() {
        service.state.withLock {
            $0.arrivals["1108"] = [
                item(route: "10", headsign: "Capitol Hill", minutes: 4, status: .onTime),
                item(route: "11", headsign: "Madison Park", minutes: 9, status: .late(minutes: 3)),
                item(route: "49", headsign: "University District", minutes: 16),
                item(route: "10", headsign: "Capitol Hill", minutes: 19, status: .early(minutes: 1)),
            ]
        }
    }

    func model(sleep: @escaping Sleep = noSleep) -> ArrivalsModel {
        ArrivalsModel(stop: fourth, service: service, savedStops: saved, formatter: formatter, sleep: sleep, now: { Date(unixTime: evening) })
    }

    @Test func loadsTheStopsArrivals() async {
        let arrivals = model()
        await arrivals.refresh()
        #expect(arrivals.title == "Pike St & 4th Ave")
        #expect(arrivals.rows.map(\.route) == ["10", "11", "49", "10"])
        #expect(arrivals.meta == "Eastbound · Stop 1108 · live, \(formatter.time(evening))")
        #expect(arrivals.realtimeNote == nil)
    }

    @Test func withoutRealtimeTheMetaSaysScheduled() async {
        service.state.withLock { $0.realtime = .unavailable(message: "Live times aren’t available right now.") }
        let arrivals = model()
        await arrivals.refresh()
        #expect(arrivals.meta == "Eastbound · Stop 1108 · scheduled, \(formatter.time(evening))")
        #expect(arrivals.realtimeNote == "Live times aren’t available right now.")
    }

    @Test func routeChipsInOrderOfArrival() async {
        let arrivals = model()
        await arrivals.refresh()
        #expect(arrivals.routes == ["10", "11", "49"])
        #expect(arrivals.filter == nil)
    }

    @Test func filteringByRoute() async {
        let arrivals = model()
        await arrivals.refresh()
        arrivals.filter = "10"
        #expect(arrivals.filteredRows.map(\.headsign) == ["Capitol Hill", "Capitol Hill"])
        arrivals.filter = nil
        #expect(arrivals.filteredRows.count == 4)
    }

    @Test func aFilterForARouteThatsGoneIsDropped() async {
        let arrivals = model()
        await arrivals.refresh()
        arrivals.filter = "49"
        service.state.withLock { $0.arrivals["1108"] = [item(route: "10", headsign: "Capitol Hill", minutes: 1)] }
        await arrivals.refresh()
        #expect(arrivals.filter == nil)
        #expect(arrivals.filteredRows.count == 1)
    }

    @Test func savingFromAllArrivals() {
        let arrivals = model()
        #expect(!arrivals.isSaved)
        arrivals.toggleSave()
        #expect(arrivals.isSaved)
        #expect(saved.ids == ["1108"])
        arrivals.toggleSave()
        #expect(saved.ids.isEmpty)
    }

    @Test func refreshesEvery30SecondsWhileVisible() async {
        let sleeps = Counter()
        let arrivals = model(sleep: { duration in
            #expect(duration == .seconds(30))
            if sleeps.increment() == 3 { throw CancellationError() }
        })
        await arrivals.autoRefresh()
        // Once at once, then after each of the two completed waits.
        #expect(service.state.withLock { $0.arrivalCalls } == ["1108", "1108", "1108"])
    }

    @Test func failuresAreShown() async {
        service.state.withLock { $0.failure = .UnknownStop(message: "Stop 1108 isn't in this agency's schedule.") }
        let arrivals = model()
        await arrivals.refresh()
        #expect(arrivals.problem == "Stop 1108 isn't in this agency's schedule.")
    }
}
