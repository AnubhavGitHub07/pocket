import Foundation
import Observation
import OBAPocketCore

/// "All Arrivals" for one stop: the next 35 minutes, filterable by route.
@MainActor
@Observable
final class ArrivalsModel {
    let stop: StopSummary
    private(set) var rows: [ArrivalRow] = []
    /// When the rows were fetched, and whether they're live.
    private(set) var meta: String
    /// Why there are no live times, when real-time failed.
    private(set) var realtimeNote: String?
    private(set) var problem: String?
    private(set) var hasLoaded = false
    /// The route shown, or `nil` for all.
    var filter: String?

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let savedStops: SavedStops
    @ObservationIgnored private let formatter: ArrivalFormatter
    @ObservationIgnored private let sleep: Sleep
    @ObservationIgnored private let now: () -> Date
    /// When the shown rows were asked for: an older refresh (pull to
    /// refresh racing the timer) that finishes late mustn't replace them.
    @ObservationIgnored private var rowsAsOf = Date.distantPast

    init(
        stop: StopSummary,
        service: any PocketService,
        savedStops: SavedStops,
        formatter: ArrivalFormatter = ArrivalFormatter(),
        sleep: @escaping Sleep = realSleep,
        now: @escaping () -> Date = Date.init
    ) {
        self.stop = stop
        self.service = service
        self.savedStops = savedStops
        self.formatter = formatter
        self.sleep = sleep
        self.now = now
        meta = stopMeta(stop, locale: formatter.locale)
    }

    private var locale: Locale { formatter.locale }

    var title: String { stop.name }

    /// Each route at the stop, in the order its next bus comes.
    var routes: [String] {
        var seen = Set<String>()
        return rows.map(\.route).filter { seen.insert($0).inserted }
    }

    var filteredRows: [ArrivalRow] {
        guard let filter else { return rows }
        return rows.filter { $0.route == filter }
    }

    var isSaved: Bool { savedStops.contains(stop.id) }

    func toggleSave() { savedStops.toggle(stop.id) }

    func refresh() async {
        let asOf = now()
        do {
            let board = try await service.arrivals(stopID: stop.id, now: asOf, windowMinutes: MapModel.windowMinutes)
            guard asOf >= rowsAsOf else { return }
            rowsAsOf = asOf
            rows = board.arrivals.map(formatter.row)
            if let filter, !routes.contains(filter) { self.filter = nil }
            let stopLine = stopMeta(stop, locale: locale)
            let time = formatter.time(asOf.unixTime)
            meta = board.realtime == .available
                ? locale.text(Words("\(stopLine) · live, \(time)", comment: "All Arrivals: the stop (“Eastbound · Stop 1108”), then that times are real-time, as of a time (8:52 PM)."))
                : locale.text(Words("\(stopLine) · scheduled, \(time)", comment: "All Arrivals: the stop (“Eastbound · Stop 1108”), then that times are from the timetable, as of a time (8:52 PM)."))
            if case let .unavailable(message) = board.realtime {
                realtimeNote = realtimeProblem(message, locale: locale)
            } else {
                realtimeNote = nil
            }
            problem = nil
        } catch {
            // An older refresh failing late mustn't flag newer rows.
            guard asOf >= rowsAsOf else { return }
            problem = riderMessage(for: error, locale: locale)
        }
        hasLoaded = true
    }

    /// Refreshes now, then every 30 seconds until canceled (when the screen
    /// goes away).
    func autoRefresh() async {
        while true {
            await refresh()
            do { try await sleep(.seconds(30)) } catch { return }
        }
    }
}
