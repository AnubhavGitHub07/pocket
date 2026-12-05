import Foundation
import OBAPocketCore
import WidgetKit

/// What the Home Screen widget shows. Built here, in the app's module, so
/// the app's tests cover it; the widget extension compiles this file too.
enum StopWidgetContent: Equatable, Sendable {
    /// No agency set up yet (or not moved where the widget can read it:
    /// after an upgrade, the app moves it on its first launch).
    case notSetUp
    /// Set up, but the schedule can't be read yet (the phone not yet
    /// unlocked since a restart): soon it can.
    case unreadable
    /// "Save a stop in OBA Pocket to see it here".
    case noSavedStops
    /// The stop's times couldn't be read.
    case unavailable(stopID: String)
    /// The stop isn't in the schedule any more (dropped by an update).
    case gone(stopID: String)
    /// A stop and its next buses (none soon, if `rows` is empty).
    case board(StopWidgetBoard)

    /// Where a tap goes: the stop on the map, or just the app.
    var url: URL? {
        switch self {
        case let .board(board): PocketLink.stop(board.stopID)
        case let .unavailable(stopID): PocketLink.stop(stopID)
        // Just the app: the map can't show a stop that's gone (My Stops
        // lists it, with Unsave).
        case .notSetUp, .unreadable, .noSavedStops, .gone: nil
        }
    }

    /// What the widget names above its `message`, if anything.
    func messageTitle(locale: Locale = .current) -> String? {
        if case let .gone(stopID) = self { stopNumber(stopID, locale: locale) } else { nil }
    }

    /// What the widget says when it has no board to show.
    func message(locale: Locale = .current) -> String {
        switch self {
        case .notSetUp, .unreadable:
            // Not "set up your city": after an upgrade the rider may be set
            // up already, which the widget can't see until the app opens.
            locale.text(Words("Open OBA Pocket to show your stops here", comment: "Widget, before the app has set up an agency (or, after an update, before the app has been opened). Keep “OBA Pocket” (the app’s name) as is."))
        case .noSavedStops:
            locale.text(Words("Save a stop in OBA Pocket to see it here", comment: "Widget, before the rider saves a stop. Keep “OBA Pocket” (the app’s name) as is."))
        case .gone:
            locale.text(Words("No longer in this agency’s schedule", comment: "My Stops: a saved stop that isn’t in the agency’s latest schedule."))
        case .unavailable, .board:
            locale.text(Words("Couldn’t get times", comment: "My Stops: the saved stops’ arrival times failed to load."))
        }
    }
}

/// A stop's next buses, as of one timeline entry.
struct StopWidgetBoard: Equatable, Sendable {
    let stopID: String
    let title: String
    /// Buses not yet gone at the entry's time, soonest first.
    let rows: [ArrivalRow]
    /// The times include real-time predictions.
    let isLive: Bool
    /// When the times were fetched ("8:52 PM"): the widget refreshes only
    /// when iOS allows, so it always says.
    let asOf: String
}

struct StopWidgetEntry: TimelineEntry, Equatable, Sendable {
    let date: Date
    let content: StopWidgetContent

    /// Made-up buses at 3rd Ave & Pike St, for the widget gallery and while
    /// the real ones load.
    static func placeholder(now: Date, locale: Locale = .current) -> StopWidgetEntry {
        let formatter = ArrivalFormatter(locale: locale)
        let buses: [(String, String, Int64, ArrivalStatus)] = [
            ("E Line", "Downtown Seattle", 4, .late(minutes: 2)),
            ("D Line", "Uptown", 9, .onTime),
            ("21", "Westwood Village", 15, .scheduled),
            ("C Line", "Alaska Junction", 22, .early(minutes: 1)),
        ]
        let rows = buses.enumerated().map { index, bus in
            let time = now.unixTime + bus.2 * 60
            let rapidRide = bus.0.hasSuffix("Line")
            return formatter.row(ArrivalItem(
                tripId: "placeholder-\(index)", routeId: bus.0, routeName: bus.0,
                routeColor: rapidRide ? "B21E28" : nil, routeTextColor: rapidRide ? "FFFFFF" : nil,
                headsign: bus.1, scheduledTime: time, predictedTime: bus.3 == .scheduled ? nil : time,
                minutesUntil: bus.2, status: bus.3
            ))
        }
        return StopWidgetEntry(date: now, content: .board(StopWidgetBoard(
            stopID: "431", title: "3rd Ave & Pike St", rows: rows, isLive: true,
            asOf: formatter.time(now.unixTime)
        )))
    }
}

/// Builds the widget's timeline: one entry a minute for half an hour from
/// one fetch, each with the minutes counted down from the buses' times.
struct StopWidgetTimeline: Sendable {
    /// Minutes of entries after the first.
    static let minutes = 30
    /// Enough buses that the last entry still looks as far ahead as the app.
    static let windowMinutes = ArrivalWindow.minutes + UInt32(minutes)

    /// The shared schedule, read-only; nil if there is none yet.
    let service: (any PocketService)?
    /// My Stops, in order.
    let savedStopIDs: [String]
    var locale: Locale = .current

    /// The entries from `now`: the chosen stop (`stopID`) while it's saved,
    /// else the first saved stop still in the schedule.
    func entries(stopID chosen: String?, now: Date) async -> [StopWidgetEntry] {
        func only(_ content: StopWidgetContent) -> [StopWidgetEntry] {
            [StopWidgetEntry(date: now, content: content)]
        }
        guard let service else { return only(.notSetUp) }
        switch await service.setupState() {
        case .ready: break
        case .unreadable: return only(.unreadable)
        // Links that don't match the schedule wait for the app to set up
        // again, as a new install waits for it to set up.
        case .notSetUp, .mismatched: return only(.notSetUp)
        }
        // The chosen stop while it's saved; else the first saved stop still
        // in the schedule (asked for only if the first has left it).
        let stopIDs = chosen.flatMap { savedStopIDs.contains($0) ? [$0] : nil } ?? savedStopIDs
        guard let first = stopIDs.first else { return only(.noSavedStops) }
        // Stops no longer in the schedule are left out.
        func firstBoard(_ ids: some Collection<String>) async throws -> StopArrivals? {
            if ids.isEmpty { return nil }
            return try await service.arrivals(stopIDs: Array(ids), now: now, windowMinutes: Self.windowMinutes).first
        }
        // The stop a failure is about: the first, or, once it's known to be
        // gone, the next (a tap opens it; the map can't show a gone stop).
        var asked = first
        let board: StopArrivals
        do {
            let shown: StopArrivals?
            if let board = try await firstBoard([first]) {
                shown = board
            } else {
                asked = stopIDs.dropFirst().first ?? first
                shown = try await firstBoard(stopIDs.dropFirst())
            }
            guard let shown else { return only(.gone(stopID: first)) }
            board = shown
        } catch {
            return only(.unavailable(stopID: asked))
        }
        let stopID = board.stopId

        let formatter = ArrivalFormatter(status: try? await service.feedStatus(), locale: locale)
        let asOf = formatter.time(now.unixTime)
        let minute = Date(unixTime: now.unixTime - now.unixTime % 60)
        let dates = [now] + (1...Self.minutes).map { minute.addingTimeInterval(TimeInterval($0 * 60)) }
        return dates.map { date in
            return StopWidgetEntry(date: date, content: .board(StopWidgetBoard(
                stopID: stopID, title: board.stopName, rows: Self.rows(board.arrivals, at: date, formatter),
                isLive: board.realtime == .available, asOf: asOf
            )))
        }
    }
}

extension StopWidgetTimeline {
    /// When to make the next timeline after `entries`. A minute's entries
    /// run out after half an hour; a problem may pass sooner. The app
    /// reloads the widget whenever its data changes.
    static func refresh(after entries: [StopWidgetEntry], now: Date = .now) -> Date {
        let last = entries.last?.date ?? now
        return switch entries.first?.content {
        case .board: last.addingTimeInterval(60)
        case .unavailable, .unreadable: last.addingTimeInterval(5 * 60)
        default: last.addingTimeInterval(30 * 60)
        }
    }

    /// The most buses (not counting canceled ones) any size shows.
    static let shownBuses = 4

    /// The buses still to come at `date`, up to `shownBuses` of them.
    static func rows(_ arrivals: [ArrivalItem], at date: Date, _ formatter: ArrivalFormatter) -> [ArrivalRow] {
        var rows: [ArrivalRow] = []
        var buses = 0
        for item in arrivals {
            let counted = item.counted(from: date)
            guard counted.minutesUntil >= 0 else { continue }
            let row = formatter.row(counted)
            rows.append(row)
            if !row.isCanceled { buses += 1 }
            if buses == shownBuses { break }
        }
        return rows
    }
}

extension ArrivalItem {
    /// This arrival with its minutes counted from `date`, by the core.
    func counted(from date: Date) -> ArrivalItem {
        arrivalCountedFrom(item: self, now: date.unixTime)
    }
}
