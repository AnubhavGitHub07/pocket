import Foundation
import OBAPocketCore
import Synchronization

/// A `PocketService` with made-up downtown Seattle stops and buses, for UI
/// tests and previews: launch with `-demo`. Nothing touches the network.
final class DemoPocketService: PocketService {
    private struct State {
        var setUp = false
        var canceled = false
    }

    private let state = Mutex(State())
    private let stepDelay: Duration

    init(setUp: Bool = false, stepDelay: Duration = .milliseconds(40)) {
        state.withLock { $0.setUp = setUp }
        self.stepDelay = stepDelay
    }

    private static let rapidRide = "B21E28"

    /// Route, colour, headsign, minutes away, status.
    private typealias Bus = (route: String, color: String?, headsign: String, minutes: Int64, status: ArrivalStatus)

    private static let stops: [(StopSummary, [Bus])] = [
        (StopSummary(id: "431", code: "431", name: "3rd Ave & Pike St", lat: 47.6098, lon: -122.3381, direction: "S", routes: ["E Line", "D Line", "C Line", "21"]), [
            ("E Line", rapidRide, "Downtown Seattle", 0, .early(minutes: 3)),
            ("D Line", rapidRide, "Uptown", 5, .early(minutes: 2)),
            ("C Line", rapidRide, "West Seattle Alaska Junction", 5, .late(minutes: 2)),
            ("21", nil, "Westwood Village via 35th Ave SW", 15, .late(minutes: 5)),
            ("D Line", rapidRide, "Uptown", 20, .canceled),
            ("21", nil, "Westwood Village via 35th Ave SW", 30, .scheduled),
        ]),
        (StopSummary(id: "575", code: "575", name: "3rd Ave & Pike St", lat: 47.6101, lon: -122.3377, direction: "N", routes: ["E Line"]), [
            ("E Line", rapidRide, "Aurora Village", 3, .onTime),
            ("E Line", rapidRide, "Aurora Village", 13, .late(minutes: 1)),
            ("E Line", rapidRide, "Aurora Village", 23, .scheduled),
        ]),
        (StopSummary(id: "1108", code: "1108", name: "Pike St & 4th Ave", lat: 47.6105, lon: -122.3368, direction: "E", routes: ["10", "11", "49"]), [
            ("10", nil, "Capitol Hill", 4, .onTime),
            ("11", nil, "Madison Park", 9, .late(minutes: 3)),
            ("49", nil, "University District", 16, .scheduled),
            ("10", nil, "Capitol Hill", 19, .early(minutes: 1)),
        ]),
        (StopSummary(id: "1086", code: "1086", name: "3rd Ave & Pine St", lat: 47.6113, lon: -122.3393, direction: "S", routes: ["E Line", "21"]), [
            ("E Line", rapidRide, "Downtown Seattle", 1, .early(minutes: 1)),
            ("21", nil, "Westwood Village via 35th Ave SW", 14, .late(minutes: 4)),
        ]),
        (StopSummary(id: "1110", code: "1110", name: "Pine St & 4th Ave", lat: 47.6119, lon: -122.3381, direction: "W", routes: ["10", "11"]), [
            ("10", nil, "Downtown Seattle", 7, .onTime),
            ("11", nil, "Downtown Seattle", 12, .onTime),
        ]),
        (StopSummary(id: "1053", code: "1053", name: "2nd Ave & Pike St", lat: 47.6090, lon: -122.3399, direction: "N", routes: ["13"]), [
            ("13", nil, "Seattle Pacific University", 6, .late(minutes: 2)),
        ]),
        (StopSummary(id: "1140", code: "1140", name: "3rd Ave & Union St", lat: 47.6086, lon: -122.3366, direction: "S", routes: ["C Line", "21"]), [
            ("C Line", rapidRide, "West Seattle Alaska Junction", 6, .late(minutes: 2)),
            ("21", nil, "Westwood Village via 35th Ave SW", 16, .late(minutes: 5)),
        ]),
    ]

    /// Two months from today, so the made-up schedule never runs out.
    private static func demoLastServiceDate() -> Int64 {
        let day = Calendar.current.dateComponents([.year, .month, .day], from: .now.addingTimeInterval(60 * 86_400))
        return Int64(day.year! * 10_000 + day.month! * 100 + day.day!)
    }

    private static func status() -> FeedStatus {
        FeedStatus(
            config: seattlePreset(), agencyName: "King County Metro", timezone: "America/Los_Angeles",
            importedAt: Date.now.unixTime - 3600, lastServiceDate: demoLastServiceDate(), stopCount: UInt64(stops.count), routeCount: 9,
            storageBytes: 51_300_000,
            lastRealtime: RealtimeCheck(checkedAt: Date.now.unixTime - 12, status: .available)
        )
    }

    func isSetUp() async -> Bool { state.withLock { $0.setUp } }

    func savedConfig() async -> FeedConfig? { state.withLock { $0.setUp } ? seattlePreset() : nil }

    func setup(
        config: FeedConfig,
        onProgress: @escaping @Sendable (SetupProgress) -> Void
    ) async throws -> FeedStatus {
        state.withLock { $0.canceled = false }
        let total: UInt64 = 10_800_000
        for step in 0...10 {
            try await pause()
            onProgress(.downloading(bytes: total * UInt64(step) / 10, totalBytes: total))
        }
        for step in 0...10 {
            try await pause()
            onProgress(.building(fraction: Double(step) / 10))
        }
        onProgress(.built(stops: UInt64(Self.stops.count)))
        onProgress(.checkingRealtime)
        // Past building the map, setup finishes even if canceled.
        try await Task.sleep(for: stepDelay)
        onProgress(.realtimeChecked(status: .available))
        state.withLock { $0.setUp = true }
        return Self.status()
    }

    private func pause() async throws {
        try await Task.sleep(for: stepDelay)
        if state.withLock({ $0.canceled }) {
            throw PocketError.Canceled(message: "Setup was canceled.")
        }
    }

    func cancelSetup() { state.withLock { $0.canceled = true } }

    func feedStatus() async throws -> FeedStatus { Self.status() }

    func mapRegion() async throws -> MapRegion? {
        MapRegion(centerLat: 47.6100, centerLon: -122.3380, latSpan: 0.006, lonSpan: 0.006)
    }

    func stops(in bounds: Bounds, maxCount: UInt32) async throws -> StopList {
        let inside = Self.stops.map(\.0).filter {
            (bounds.minLat...bounds.maxLat).contains($0.lat) && (bounds.minLon...bounds.maxLon).contains($0.lon)
        }
        return StopList(stops: Array(inside.prefix(Int(maxCount))), limitExceeded: inside.count > maxCount)
    }

    func searchStops(query: String, limit: UInt32) async throws -> StopList {
        let found = Self.stops.map(\.0).filter {
            $0.name.localizedCaseInsensitiveContains(query) || $0.id.hasPrefix(query)
        }
        return StopList(stops: Array(found.prefix(Int(limit))), limitExceeded: found.count > limit)
    }

    func stop(id: String) async throws -> StopSummary? {
        Self.stops.first { $0.0.id == id }?.0
    }

    func arrivals(stopID: String, now: Date, windowMinutes: UInt32) async throws -> StopArrivals {
        guard let (stop, buses) = Self.stops.first(where: { $0.0.id == stopID }) else {
            throw PocketError.UnknownStop(message: "Stop \(stopID) isn't in this agency's schedule.")
        }
        return StopArrivals(
            stopId: stop.id, stopName: stop.name,
            arrivals: buses.enumerated().map { index, bus in Self.item(bus, index: index, now: now) },
            realtime: .available
        )
    }

    func arrivals(stopIDs: [String], now: Date, windowMinutes: UInt32) async throws -> [StopArrivals] {
        var boards: [StopArrivals] = []
        for id in stopIDs {
            if let board = try? await arrivals(stopID: id, now: now, windowMinutes: windowMinutes) {
                boards.append(board)
            }
        }
        return boards
    }

    func reset() async throws { state.withLock { $0.setUp = false } }

    private static func item(_ bus: Bus, index: Int, now: Date) -> ArrivalItem {
        let predicted = now.unixTime + bus.minutes * 60
        let deviation: Int64 = switch bus.status {
        case let .early(m): -Int64(m)
        case let .late(m): Int64(m)
        default: 0
        }
        let predictedTime: Int64? = switch bus.status {
        case .early, .late, .onTime: predicted
        default: nil
        }
        return ArrivalItem(
            tripId: "\(bus.route)-\(index)", routeId: bus.route, routeName: bus.route,
            routeColor: bus.color, routeTextColor: bus.color == nil ? nil : "FFFFFF",
            headsign: bus.headsign, scheduledTime: predicted - deviation * 60,
            predictedTime: predictedTime, minutesUntil: bus.minutes, status: bus.status
        )
    }
}
