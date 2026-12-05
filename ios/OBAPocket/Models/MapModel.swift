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
    /// Saved, but no longer in the schedule: the card says so, with a
    /// button that removes it.
    var isGone = false
}

/// The home screen: the stop map, search, the selected stop, and My Stops.
@MainActor
@Observable
final class MapModel {
    /// The most pins drawn at once.
    static let maxPins: UInt32 = 150

    /// The agency's whole area.
    private(set) var initialRegion: MapRegion?
    /// Where the map was left, if it's in the agency's area: the map starts
    /// here instead.
    private(set) var initialPlace: MapPlace?
    /// Stops in the viewport.
    private(set) var stops: [StopSummary] = []
    /// More stops are in view than are drawn: zoom in to see them all.
    private(set) var showsZoomHint = false

    var query = "" {
        didSet { if query != oldValue { scheduleSearch() } }
    }
    private(set) var searchResults: [StopSummary] = []
    private(set) var noResults = false
    /// Why the search failed.
    private(set) var searchProblem: String?
    private(set) var focus: MapFocus?

    private(set) var selected: StopSummary?
    /// Every bus at the selected stop in the arrival window; nil until
    /// they load.
    private(set) var selectedRows: [ArrivalRow]?
    /// Why the selected stop's buses couldn't load.
    private(set) var selectionProblem: String?
    /// Why the selected stop has no live times, when real-time failed.
    private(set) var selectedRealtimeNote: String?
    /// The selected stop's route shown, or `nil` for all.
    var selectedFilter: String?

    private(set) var board: [BoardStop] = []
    private(set) var boardStatus: String
    /// The schedule has run out: say so above the stops (set by AppModel).
    var scheduleNote: String?
    /// How far up the panel under the map is pulled.
    var sheetDetent: SheetDetent = .medium
    /// Pulled all the way up.
    var sheetExpanded: Bool {
        get { sheetDetent == .large }
        set { sheetDetent = newValue ? .large : .medium }
    }

    @ObservationIgnored private(set) var pendingViewport: Task<Void, Never>?
    @ObservationIgnored private(set) var pendingSearch: Task<Void, Never>?
    @ObservationIgnored private(set) var pendingSelection: Task<Void, Never>?

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let savedStops: SavedStops
    @ObservationIgnored private let formatter: ArrivalFormatter
    /// Stop names and directions don't change between refreshes.
    @ObservationIgnored private var knownStops: [String: StopSummary] = [:]
    @ObservationIgnored private let sleep: Sleep
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private var focusRequests = 0
    /// The viewport last asked for, to reload its pins after Update Now.
    @ObservationIgnored private var lastBounds: Bounds?
    /// When the shown My Stops times were asked for: an older refresh that
    /// finishes late mustn't replace them.
    @ObservationIgnored private var boardAsOf = Date.distantPast
    /// When the selected stop's shown times were asked for, likewise.
    @ObservationIgnored private var selectionAsOf = Date.distantPast

    init(
        service: any PocketService,
        savedStops: SavedStops,
        formatter: ArrivalFormatter = ArrivalFormatter(),
        sleep: @escaping Sleep = realSleep,
        now: @escaping () -> Date = Date.init,
        defaults: UserDefaults? = nil
    ) {
        self.service = service
        self.savedStops = savedStops
        self.formatter = formatter
        self.sleep = sleep
        self.now = now
        self.defaults = defaults
        leftAt = Self.place(in: defaults)
        boardStatus = formatter.locale.text(Self.noneSaved)
    }

    /// Where the map was last left, kept between launches (`nil` in tests:
    /// not kept).
    @ObservationIgnored private var defaults: UserDefaults?
    static let lastPlaceKey = "lastMapPlace"

    /// Change Agency: forgets where the map was left, and stops keeping it,
    /// so this map's last moves as it goes away aren't kept for the next
    /// agency.
    func forgetPlace() {
        defaults?.removeObject(forKey: Self.lastPlaceKey)
        defaults = nil
    }

    /// Where the map was left, read before the map shows: its first move (to
    /// wherever it starts before it's placed) would otherwise replace it.
    @ObservationIgnored private let leftAt: MapPlace?

    /// Whether the map has had somewhere to start. Stays set when a later
    /// `load()` can't read the agency's area, so the map keeps being kept.
    @ObservationIgnored private var placed = false

    private static func place(in defaults: UserDefaults?) -> MapPlace? {
        guard let v = defaults?.array(forKey: lastPlaceKey) as? [Double], v.count == 3 || v.count == 4,
              v.allSatisfy(\.isFinite), v[2] > 0 else { return nil }
        return MapPlace(lat: v[0], lon: v[1], distance: v[2], heading: v.count == 4 ? v[3] : 0)
    }

    private static let noneSaved = Words("None saved yet", comment: "My Stops, before the rider saves a stop.")

    private var locale: Locale { formatter.locale }

    /// Where the map starts (where it was left, if that's in the agency's
    /// area, else the whole area), and My Stops.
    func load() async {
        // After Update Now, stop names and directions may have changed.
        knownStops = [:]
        let agency = try? await service.mapRegion()
        initialPlace = leftAt.flatMap { last in
            agency?.contains(lat: last.lat, lon: last.lon) == true ? last : nil
        }
        if agency != nil { placed = true }
        initialRegion = agency
        // The pins and the selected stop may be from the old schedule.
        if let lastBounds { viewportChanged(lastBounds) }
        await refreshBoard()
        await refreshSelection()
    }

    // MARK: The viewport

    /// The pins to draw: the viewport's stops, plus the selected stop.
    var pins: [StopSummary] {
        guard let selected, !stops.contains(where: { $0.id == selected.id }) else { return stops }
        return stops + [selected]
    }

    /// Call as the map moves, with its camera; loads its stops once it rests
    /// a moment, and remembers the camera for the next launch.
    func viewportChanged(_ bounds: Bounds, camera: MapPlace? = nil) {
        lastBounds = bounds
        // Not before the map has somewhere to start: until then it's
        // wherever the map view begins, not where the rider left it.
        if placed, let camera {
            defaults?.set([camera.lat, camera.lon, camera.distance, camera.heading], forKey: Self.lastPlaceKey)
        }
        pendingViewport?.cancel()
        pendingViewport = Task {
            do {
                try await sleep(.milliseconds(300))
                let found = try await service.stops(in: bounds, maxCount: Self.maxPins)
                try Task.checkCancellation()
                stops = found.stops
                showsZoomHint = found.limitExceeded
            } catch {
                // Canceled, or failed: keep the pins already drawn.
            }
        }
    }

    // MARK: Search

    var isSearching: Bool { !trimmedQuery.isEmpty }

    private var trimmedQuery: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    private func scheduleSearch() {
        pendingSearch?.cancel()
        // "No stops match" (or its failure) was about the old text.
        noResults = false
        searchProblem = nil
        let text = trimmedQuery
        guard !text.isEmpty else {
            searchResults = []
            noResults = false
            return
        }
        pendingSearch = Task {
            do {
                try await sleep(.milliseconds(250))
                let found = try await service.searchStops(query: text, limit: 5)
                try Task.checkCancellation()
                searchResults = found.stops
                noResults = found.stops.isEmpty
            } catch {
                // Failed, not replaced by newer text: don't leave the old
                // text's results showing (and tappable) under this text, and
                // say why there are none.
                if !Task.isCancelled {
                    searchResults = []
                    searchProblem = riderMessage(for: error, locale: locale)
                }
            }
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
            selectedRows = nil
            selectionProblem = nil
            selectedRealtimeNote = nil
            selectedFilter = nil
            selectionAsOf = .distantPast
        }
        selected = stop
        sheetExpanded = false
        pendingSelection?.cancel()
        pendingSelection = Task { await refreshSelection() }
    }

    func closeSelection() {
        // Back to My Stops with the map in sight.
        if sheetExpanded { sheetExpanded = false }
        pendingSelection?.cancel()
        selected = nil
        selectedRows = nil
        selectionProblem = nil
        selectedRealtimeNote = nil
        selectedFilter = nil
    }

    /// A saved stop tapped in My Stops: centre on it and select it.
    func open(_ id: String) async {
        guard let stop = try? await service.stop(id: id) else { return }
        choose(stop)
    }

    var selectedMeta: String { selected.map { stopMeta($0, locale: locale) } ?? "" }

    /// Each route at the selected stop, in the order its next bus comes.
    var selectedRoutes: [String] {
        var seen = Set<String>()
        return (selectedRows ?? []).map(\.route).filter { seen.insert($0).inserted }
    }

    /// The selected stop's buses on the filtered route, or all of them.
    var filteredSelectedRows: [ArrivalRow] {
        let rows = selectedRows ?? []
        guard let selectedFilter else { return rows }
        return rows.filter { $0.route == selectedFilter }
    }

    private func refreshSelection() async {
        guard let stop = selected else { return }
        let asOf = now()
        do {
            let board = try await service.arrivals(stopID: stop.id, now: asOf, windowMinutes: ArrivalWindow.minutes)
            // An older refresh (a tap racing the timer) mustn't replace newer times.
            guard selected?.id == stop.id, asOf >= selectionAsOf else { return }
            selectionAsOf = asOf
            selectedRows = board.arrivals.map(formatter.row)
            if let selectedFilter, !selectedRoutes.contains(selectedFilter) { self.selectedFilter = nil }
            if case let .unavailable(message) = board.realtime {
                selectedRealtimeNote = realtimeProblem(message, locale: locale)
            } else {
                selectedRealtimeNote = nil
            }
            selectionProblem = nil
        } catch {
            guard selected?.id == stop.id, asOf >= selectionAsOf else { return }
            selectionProblem = riderMessage(for: error, locale: locale)
        }
    }

    // MARK: My Stops

    func isSaved(_ id: String) -> Bool { savedStops.contains(id) }

    func toggleSave(_ id: String) {
        savedStops.toggle(id)
        Task { await refreshBoard() }
    }

    /// Unsaves `id` (Remove, on a stop the schedule no longer has): its card
    /// goes at once, and a second tap can't save it again as a toggle would.
    func unsave(_ id: String) {
        guard savedStops.contains(id) else { return }
        savedStops.toggle(id)
        board.removeAll { $0.id == id }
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
            boardStatus = locale.text(Self.noneSaved)
            return
        }
        let asOf = now()
        guard let boards = try? await service.arrivals(stopIDs: ids, now: asOf, windowMinutes: ArrivalWindow.minutes)
        else {
            // Not "None saved yet": there are saved stops, their times failed.
            // Nor if a newer refresh already showed times.
            if savedStops.ids == ids, asOf >= boardAsOf {
                boardStatus = locale.text(Words("Couldn’t get times", comment: "My Stops: the saved stops’ arrival times failed to load."))
                // Don't keep showing a stop the rider just unsaved.
                board.removeAll { !ids.contains($0.id) }
            }
            return
        }
        // A saved stop the schedule no longer has gets no board: it stays
        // listed, in the order saved, so the rider can remove it.
        let found = Dictionary(boards.map { ($0.stopId, $0) }, uniquingKeysWith: { first, _ in first })
        var entries: [BoardStop] = []
        for id in ids {
            guard let arrivals = found[id] else {
                entries.append(BoardStop(
                    id: id, title: stopNumber(id, locale: locale),
                    subtitle: locale.text(Words("No longer in this agency’s schedule", comment: "My Stops: a saved stop that isn’t in the agency’s latest schedule.")),
                    rows: [], isGone: true
                ))
                continue
            }
            let summary = await summary(of: id)
            entries.append(BoardStop(
                id: id,
                title: summary?.name ?? arrivals.stopName,
                subtitle: summary.map { stopMeta($0, locale: locale) } ?? stopNumber(id, locale: locale),
                rows: arrivals.arrivals.map(formatter.row)
            ))
        }
        // The list may have changed while loading.
        guard savedStops.ids == ids, asOf >= boardAsOf else { return }
        boardAsOf = asOf
        board = entries
        let live = boards.contains { $0.realtime == .available }
        let time = formatter.time(asOf.unixTime)
        boardStatus = live
            ? locale.text(Words("Live · \(time)", comment: "My Stops: times include real-time data, as of the time shown (8:52 PM)."))
            : locale.text(Words("Scheduled times · \(time)", comment: "My Stops: times are from the timetable only, as of the time shown (8:52 PM)."))
    }

    private func summary(of id: String) async -> StopSummary? {
        if let known = knownStops[id] { return known }
        let found = try? await service.stop(id: id)
        knownStops[id] = found
        return found
    }

    /// Refreshes My Stops and the selected stop.
    func refresh() async {
        await refreshBoard()
        await refreshSelection()
    }

    /// Refreshes My Stops and the selected stop every 30 seconds until
    /// canceled (the view's `.task` does that when the map goes away).
    func autoRefresh() async {
        while true {
            do { try await sleep(.seconds(30)) } catch { return }
            await refresh()
        }
    }
}

/// A map camera: the point under the centre, and how far above it.
struct MapPlace: Equatable {
    let lat: Double
    let lon: Double
    /// Metres from the ground.
    let distance: Double
    /// Degrees clockwise from north at the top of the map.
    var heading: Double = 0
}

extension MapRegion {
    /// Whether the point is inside the region.
    func contains(lat: Double, lon: Double) -> Bool {
        abs(lat - centerLat) <= latSpan / 2 && abs(lon - centerLon) <= lonSpan / 2
    }
}
