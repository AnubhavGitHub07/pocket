import Foundation
import Observation
import OBAPocketCore

/// A point the map should move to (a search result the rider chose).
struct MapFocus: Equatable {
    let latitude: Double
    let longitude: Double
    /// Distinguishes two requests for the same point.
    let request: Int
}

/// A saved stop and its next buses, for My Stops.
struct BoardStop: Identifiable, Equatable {
    let id: String
    let title: String
    let subtitle: String
    let rows: [ArrivalRow]
}

/// "Southbound · Stop 431".
func stopMeta(_ stop: StopSummary) -> String {
    let directions = [
        "N": "Northbound", "S": "Southbound", "E": "Eastbound", "W": "Westbound",
        "NE": "Northeastbound", "NW": "Northwestbound", "SE": "Southeastbound", "SW": "Southwestbound",
    ]
    let direction = stop.direction.flatMap { directions[$0.uppercased()] }
    return [direction, "Stop \(stop.code ?? stop.id)"].compactMap(\.self).joined(separator: " · ")
}

/// The home screen: the stop map, search, the selected stop, and My Stops.
@MainActor
@Observable
final class MapModel {
    /// Arrivals from 5 minutes ago to this many minutes ahead.
    static let windowMinutes: UInt32 = 35
    /// The most pins drawn at once.
    static let maxPins: UInt32 = 150

    private(set) var initialRegion: MapRegion?
    /// Stops in the viewport.
    private(set) var stops: [StopSummary] = []
    /// More stops are in view than are drawn: zoom in to see them all.
    private(set) var showsZoomHint = false

    var query = "" {
        didSet { if query != oldValue { scheduleSearch() } }
    }
    private(set) var searchResults: [StopSummary] = []
    private(set) var noResults = false
    private(set) var focus: MapFocus?

    private(set) var selected: StopSummary?
    private(set) var selectedArrivals: [ArrivalRow] = []
    /// The selected stop's arrivals have loaded (there may be none).
    private(set) var selectedLoaded = false

    private(set) var board: [BoardStop] = []
    private(set) var boardStatus = "None saved yet"
    var sheetExpanded = false
    /// Why loading failed, if it did.
    private(set) var problem: String?

    @ObservationIgnored private(set) var pendingViewport: Task<Void, Never>?
    @ObservationIgnored private(set) var pendingSearch: Task<Void, Never>?
    @ObservationIgnored private(set) var pendingSelection: Task<Void, Never>?

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored let savedStops: SavedStops
    @ObservationIgnored var formatter: ArrivalFormatter
    @ObservationIgnored private let sleep: Sleep
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private var focusRequests = 0

    init(
        service: any PocketService,
        savedStops: SavedStops,
        formatter: ArrivalFormatter = ArrivalFormatter(),
        sleep: @escaping Sleep = realSleep,
        now: @escaping () -> Date = Date.init
    ) {
        self.service = service
        self.savedStops = savedStops
        self.formatter = formatter
        self.sleep = sleep
        self.now = now
    }

    /// Where the map starts, and My Stops.
    func load() async {
        initialRegion = try? await service.mapRegion()
        await refreshBoard()
    }

    // MARK: The viewport

    /// The pins to draw: the viewport's stops, plus the selected stop.
    var pins: [StopSummary] {
        guard let selected, !stops.contains(where: { $0.id == selected.id }) else { return stops }
        return stops + [selected]
    }

    /// Call as the map moves; loads its stops once it rests a moment.
    func viewportChanged(_ bounds: Bounds) {
        pendingViewport?.cancel()
        pendingViewport = Task {
            do {
                try await sleep(.milliseconds(300))
                let found = try await service.stops(in: bounds, maxCount: Self.maxPins)
                try Task.checkCancellation()
                stops = found.stops
                showsZoomHint = found.limitExceeded
            } catch is CancellationError {
            } catch {
                problem = riderMessage(for: error)
            }
        }
    }

    // MARK: Search

    var isSearching: Bool { !trimmedQuery.isEmpty }

    private var trimmedQuery: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    private func scheduleSearch() {
        pendingSearch?.cancel()
        let text = trimmedQuery
        guard !text.isEmpty else {
            searchResults = []
            noResults = false
            return
        }
        pendingSearch = Task {
            do {
                try await sleep(.milliseconds(250))
                let found = try await service.searchStops(query: text, limit: 20)
                try Task.checkCancellation()
                searchResults = found.stops
                noResults = found.stops.isEmpty
            } catch {}
        }
    }

    /// The rider tapped a search result: centre on it and select it.
    func choose(_ stop: StopSummary) {
        query = ""
        focusRequests += 1
        focus = MapFocus(latitude: stop.lat, longitude: stop.lon, request: focusRequests)
        select(stop)
    }

    // MARK: Selection

    func select(_ stop: StopSummary) {
        if selected?.id != stop.id {
            selectedArrivals = []
            selectedLoaded = false
        }
        selected = stop
        sheetExpanded = false
        pendingSelection?.cancel()
        pendingSelection = Task { await refreshSelection() }
    }

    func closeSelection() {
        pendingSelection?.cancel()
        selected = nil
        selectedArrivals = []
        selectedLoaded = false
    }

    /// A saved stop tapped in My Stops: centre on it and select it.
    func open(_ id: String) async {
        guard let stop = try? await service.stop(id: id) else { return }
        choose(stop)
    }

    /// The selected stop's next three buses.
    var selectedRows: [ArrivalRow] { Array(selectedArrivals.prefix(3)) }

    var selectedMeta: String { selected.map(stopMeta) ?? "" }

    private func refreshSelection() async {
        guard let stop = selected else { return }
        guard let board = try? await service.arrivals(stopID: stop.id, now: now(), windowMinutes: Self.windowMinutes),
              selected?.id == stop.id
        else { return }
        selectedArrivals = board.arrivals.map(formatter.row)
        selectedLoaded = true
    }

    // MARK: My Stops

    func isSaved(_ id: String) -> Bool { savedStops.contains(id) }

    func toggleSave(_ id: String) {
        savedStops.toggle(id)
        Task { await refreshBoard() }
    }

    /// Two buses per stop, or four with the sheet expanded.
    func rows(for stop: BoardStop) -> [ArrivalRow] {
        Array(stop.rows.prefix(sheetExpanded ? 4 : 2))
    }

    func refreshBoard() async {
        let ids = savedStops.ids
        guard !ids.isEmpty else {
            board = []
            boardStatus = "None saved yet"
            return
        }
        let asOf = now()
        guard let boards = try? await service.arrivals(stopIDs: ids, now: asOf, windowMinutes: Self.windowMinutes)
        else { return }
        var entries: [BoardStop] = []
        for arrivals in boards {
            let summary = try? await service.stop(id: arrivals.stopId)
            entries.append(BoardStop(
                id: arrivals.stopId,
                title: summary?.name ?? arrivals.stopName,
                subtitle: summary.map(stopMeta) ?? "Stop \(arrivals.stopId)",
                rows: arrivals.arrivals.map(formatter.row)
            ))
        }
        // The list may have changed while loading.
        guard savedStops.ids == ids else { return }
        board = entries
        let live = boards.contains { $0.realtime == .available }
        boardStatus = "\(live ? "Live" : "Scheduled times") · \(formatter.time(asOf.unixTime))"
    }

    /// Refreshes My Stops and the selected stop every 30 seconds until
    /// canceled (the view's `.task` does that when the map goes away).
    func autoRefresh() async {
        while true {
            do { try await sleep(.seconds(30)) } catch { return }
            await refreshBoard()
            await refreshSelection()
        }
    }
}
