// Proves the package links and the generated API works, against the repo's
// GTFS fixture feed. Runs on the Mac: `swift test` in ios/OBAPocketCore.
import Foundation
import Testing
import OBAPocketCore

/// 2026-11-30 (a Monday) 14:00 in Seattle, when the fixture's buses run.
private let monday2pm: Int64 = 1_796_076_000

/// Collects setup's progress reports (called on the setup thread).
private final class Recorder: SetupListener, @unchecked Sendable {
    private let lock = NSLock()
    private var reports: [SetupProgress] = []

    func onProgress(progress: SetupProgress) {
        lock.withLock { reports.append(progress) }
    }

    var seen: [SetupProgress] { lock.withLock { reports } }
}

#if os(macOS)
/// The fixture feed (crates/oba-pocket-db/tests/fixtures/gtfs), zipped into
/// a temporary directory.
private func fixtureZip(in dir: URL) throws -> URL {
    let gtfs = URL(filePath: #filePath)
        .deletingLastPathComponent()
        .appending(path: "../../../../crates/oba-pocket-db/tests/fixtures/gtfs")
        .standardizedFileURL
    let zip = dir.appending(path: "gtfs.zip")
    let process = Process()
    process.executableURL = URL(filePath: "/usr/bin/zip")
    process.currentDirectoryURL = gtfs
    let files = try FileManager.default.contentsOfDirectory(atPath: gtfs.path(percentEncoded: false))
    process.arguments = ["-q", zip.path(percentEncoded: false)] + files.filter { $0.hasSuffix(".txt") }
    try process.run()
    process.waitUntilExit()
    #expect(process.terminationStatus == 0)
    return zip
}

#endif

private func temporaryDirectory() throws -> URL {
    let dir = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    return dir
}

#if os(macOS)
// Zips the fixture with /usr/bin/zip, so it runs on the Mac only; the other
// tests also run on the iOS simulator, proving the iOS slices link.
@Test func setsUpAndShowsArrivals() throws {
    let dir = try temporaryDirectory()
    defer { try? FileManager.default.removeItem(at: dir) }
    let zip = try fixtureZip(in: dir)
    let dataDir = dir.appending(path: "data").path(percentEncoded: false)

    let pocket = try Pocket(dataDir: dataDir)
    #expect(!pocket.isSetUp())

    let recorder = Recorder()
    let config = FeedConfig(
        staticUrl: zip.absoluteString, tripUpdatesUrl: nil, headers: [])
    let status = try pocket.setup(config: config, listener: recorder)
    #expect(status.agencyName == "Metro Transit")
    #expect(status.stopCount > 0)
    #expect(pocket.isSetUp())
    #expect(recorder.seen.contains(.built(stops: status.stopCount)))
    #expect(recorder.seen.last == .realtimeChecked(status: .notConfigured))

    let region = try #require(try pocket.mapRegion())
    #expect(region.latSpan > 0)

    let downtown = try pocket.stopsInBounds(
        minLat: 47.605, maxLat: 47.615, minLon: -122.345, maxLon: -122.33, maxCount: 100)
    #expect(downtown.stops.contains { $0.id == "1000" })

    let found = try pocket.searchStops(query: "pike", limit: 10)
    #expect(found.stops.first?.name == "3rd Ave & Pike St")

    let board = try pocket.arrivals(stopId: "1000", nowUnix: monday2pm, windowMinutes: 35)
    #expect(board.stopName == "3rd Ave & Pike St")
    #expect(board.realtime == .notConfigured)
    do {
        _ = try pocket.arrivals(stopId: "no-such-stop", nowUnix: monday2pm, windowMinutes: 35)
        Issue.record("an unknown stop should fail")
    } catch let error as PocketError {
        #expect(error.problem == .unknownStop("no-such-stop"))
    }
    let eLine = try #require(board.arrivals.first { $0.tripId == "E-1" })
    #expect(eLine.routeName == "E Line")
    #expect(eLine.status == .scheduled)
    #expect(eLine.minutesUntil == 8)

    // The next launch picks up the setup.
    let reopened = try Pocket(dataDir: dataDir)
    #expect(reopened.isSetUp())
    #expect(reopened.savedConfig() == config)

    try reopened.reset()
    #expect(!reopened.isSetUp())
}

/// The app's layout: setup works in its own directory, the widget reads the
/// shared one.
@Test func theWidgetReadsWhatTheAppSetUp() throws {
    let dir = try temporaryDirectory()
    defer { try? FileManager.default.removeItem(at: dir) }
    let zip = try fixtureZip(in: dir)
    let work = dir.appending(path: "work").path(percentEncoded: false)
    let shared = dir.appending(path: "shared").path(percentEncoded: false)

    let app = try Pocket.withDirectories(workDir: work, sharedDir: shared)
    let config = FeedConfig(
        staticUrl: zip.absoluteString, tripUpdatesUrl: nil, headers: [])
    _ = try app.setup(config: config, listener: Recorder())
    // A schedule (`feed-<id>.sqlite`) and its links, nothing else.
    let files = try FileManager.default.contentsOfDirectory(atPath: shared).sorted()
    #expect(files.count == 2 && files[0].hasPrefix("feed-") && files[0].hasSuffix(".sqlite"))
    #expect(files.last == "state.json")

    let widget = try Pocket.reader(sharedDir: shared)
    #expect(widget.isSetUp())
    let boards = try widget.arrivalsForStops(stopIds: ["1000"], nowUnix: monday2pm, windowMinutes: 35)
    #expect(boards.first?.stopName == "3rd Ave & Pike St")
    #expect(throws: PocketError.self) { try widget.reset() }

    try app.reset()
    #expect(try !Pocket.reader(sharedDir: shared).isSetUp())
}
#endif

@Test func errorsCarryRiderMessages() throws {
    let dir = try temporaryDirectory()
    defer { try? FileManager.default.removeItem(at: dir) }
    let pocket = try Pocket(dataDir: dir.path(percentEncoded: false))
    let config = FeedConfig(
        staticUrl: "metro.example.com/gtfs.zip", tripUpdatesUrl: nil,
        headers: [])
    do {
        _ = try pocket.setup(config: config, listener: Recorder())
        Issue.record("setup should fail")
    } catch let error as PocketError {
        guard case .InvalidUrl = error else {
            Issue.record("unexpected \(error)")
            return
        }
        #expect(error.localizedDescription.contains("isn't a web address"))
        #expect(error.problem == .invalidURL("metro.example.com/gtfs.zip"))
    }
    do {
        _ = try pocket.feedStatus()
        Issue.record("feedStatus should fail")
    } catch let error as PocketError {
        #expect(error.problem == .notSetUp)
        #expect(RiderProblem(message: error.message) == .notSetUp)
    }
}

/// The core's errors reach Swift as English text: each message the core
/// writes is recognised, with its details, so the app can translate it.
@Test func recognisesEachRiderMessage() {
    let cases: [(String, RiderProblem)] = [
        ("OneBusAway Pocket isn't set up yet. Choose your transit agency to start.", .notSetUp),
        ("Couldn't connect. Check your internet connection and try again.", .offline),
        ("The server answered with an error (HTTP 404). Check the link and try again.", .serverError(status: 404)),
        ("\u{201c}metro.example.com\u{201d} isn't a web address. Links start with https://.", .invalidURL("metro.example.com")),
        ("That link didn't download a GTFS schedule. Check that it points to the agency's GTFS .zip file.", .notAGTFSZip),
        ("The agency's schedule couldn't be read: stops.txt is missing.", .badSchedule("stops.txt is missing")),
        ("Stop 431 isn't in this agency's schedule.", .unknownStop("431")),
        ("Setup was canceled.", .canceled),
        ("Couldn't save to this device: disk full.", .storage("disk full")),
        ("The real-time feed couldn't be read.", .realtimeUnreadable),
        ("Something new.", .other("Something new.")),
        ("The header \u{201c}X Key\u{201d} can't be sent. Check its name and value for spaces or line breaks.", .invalidHeader("X Key")),
    ]
    for (message, problem) in cases {
        #expect(RiderProblem(message: message) == problem, "\(message)")
    }
    #expect(PocketError.ServerError(message: cases[2].0).problem == .serverError(status: 404))
    #expect(PocketError.UnknownStop(message: cases[6].0).problem == .unknownStop("431"))
    #expect(PocketError.BadSchedule(message: cases[5].0).problem == .badSchedule("stops.txt is missing"))
    #expect(PocketError.Storage(message: cases[8].0).problem == .storage("disk full"))
}

@Test func seattlePresetHasRealtime() {
    let preset = seattlePreset()
    #expect(preset.staticUrl.hasPrefix("https://"))
    #expect(preset.tripUpdatesUrl != nil)
}
