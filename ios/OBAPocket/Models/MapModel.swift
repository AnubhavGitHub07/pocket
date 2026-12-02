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
func stopMeta(_ stop: StopSummary, locale: Locale = .current) -> String {
    let number = stop.code ?? stop.id
    guard let direction = stop.direction.flatMap({ directionName($0, locale: locale) }) else {
        return stopNumber(number, locale: locale)
    }
    return locale.text(Words(
        "\(direction) · Stop \(number)",
        comment: "Which way a stop’s buses go, then its number: “Southbound · Stop 431”."
    ))
}

/// "Stop 431".
func stopNumber(_ number: String, locale: Locale = .current) -> String {
    locale.text(Words("Stop \(number)", comment: "A stop’s number (or ID), as riders see it on the sign."))
}

/// "Southbound", for GTFS's compass directions.
func directionName(_ compass: String, locale: Locale = .current) -> String? {
    let name: Words? = switch compass.uppercased() {
    case "N": Words("Northbound", comment: "Direction of travel at a stop.")
    case "S": Words("Southbound", comment: "Direction of travel at a stop.")
    case "E": Words("Eastbound", comment: "Direction of travel at a stop.")
    case "W": Words("Westbound", comment: "Direction of travel at a stop.")
    case "NE": Words("Northeastbound", comment: "Direction of travel at a stop.")
    case "NW": Words("Northwestbound", comment: "Direction of travel at a stop.")
    case "SE": Words("Southeastbound", comment: "Direction of travel at a stop.")
    case "SW": Words("Southwestbound", comment: "Direction of travel at a stop.")
    default: nil
    }
    return name.map(locale.text)
}

/// The home screen: the stop map, search, the selected stop, and My Stops.
@MainActor
@Observable
final class MapModel {
    /// Arrivals from 5 minutes ago to this many minutes ahead.
    static let windowMinutes: UInt32 = 35
    /// The most pins drawn at once.
    static let maxPins: UInt32 = 150
    static var noBuses: Words {
        Words("No buses in the next \(Int(windowMinutes)) minutes.", comment: "No arrivals at a stop soon. The variable is a number of minutes.")
    }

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
    /// Why the search failed.
    private(set) var searchProblem: String?
    private(set) var focus: MapFocus?

    private(set) var selected: StopSummary?
    /// The selected stop's next three buses; nil until they load.
    private(set) var selectedRows: [ArrivalRow]?
    /// Why the selected stop's buses couldn't load.
    private(set) var selectionProblem: String?

    private(set) var board: [BoardStop] = []
    private(set) var boardStatus: String
    var sheetExpanded = false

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
        now: @escaping () -> Date = Date.init
    ) {
        self.service = service
        self.savedStops = savedStops
        self.formatter = formatter
        self.sleep = sleep
        self.now = now
        boardStatus = formatter.locale.text(Self.noneSaved)
    }

    private static let noneSaved = Words("None saved yet", comment: "My Stops, before the rider saves a stop.")

    private var locale: Locale { formatter.locale }

    /// Where the map starts, and My Stops.
    func load() async {
        // After Update Now, stop names and directions may have changed.
        knownStops = [:]
        initialRegion = try? await service.mapRegion()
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

    /// Call as the map moves; loads its stops once it rests a moment.
    func viewportChanged(_ bounds: Bounds) {
        lastBounds = bounds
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
            selectionAsOf = .distantPast
        }
        selected = stop
        sheetExpanded = false
        pendingSelection?.cancel()
        pendingSelection = Task { await refreshSelection() }
    }

    func closeSelection() {
        pendingSelection?.cancel()
        selected = nil
        selectedRows = nil
        selectionProblem = nil
    }

    /// A saved stop tapped in My Stops: centre on it and select it.
    func open(_ id: String) async {
        guard let stop = try? await service.stop(id: id) else { return }
        choose(stop)
    }

    var selectedMeta: String { selected.map { stopMeta($0, locale: locale) } ?? "" }

    private func refreshSelection() async {
        guard let stop = selected else { return }
        let asOf = now()
        do {
            let board = try await service.arrivals(stopID: stop.id, now: asOf, windowMinutes: Self.windowMinutes)
            // An older refresh (a tap racing the timer) mustn't replace newer times.
            guard selected?.id == stop.id, asOf >= selectionAsOf else { return }
            selectionAsOf = asOf
            selectedRows = board.arrivals.prefix(3).map(formatter.row)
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
        guard let boards = try? await service.arrivals(stopIDs: ids, now: asOf, windowMinutes: Self.windowMinutes)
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
        var entries: [BoardStop] = []
        for arrivals in boards {
            let summary = await summary(of: arrivals.stopId)
            entries.append(BoardStop(
                id: arrivals.stopId,
                title: summary?.name ?? arrivals.stopName,
                subtitle: summary.map { stopMeta($0, locale: locale) } ?? stopNumber(arrivals.stopId, locale: locale),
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
