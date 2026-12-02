import Foundation
import Observation
import OBAPocketCore

/// Sleeps for a duration; injected so tests needn't wait.
typealias Sleep = @Sendable (Duration) async throws -> Void

let realSleep: Sleep = { try await Task.sleep(for: $0) }

/// What to tell a rider when something fails.
func riderMessage(for error: any Error) -> String {
    (error as? PocketError)?.message ?? "Something went wrong. Try again."
}

/// "Building your map": downloads the schedule, builds the stop map, and
/// checks real-time, as three steps with progress.
@MainActor
@Observable
final class SetupModel {
    enum StepState: Equatable {
        case waiting
        /// `fraction` is nil when progress can't be measured.
        case active(detail: String, fraction: Double?)
        case done(detail: String)
        /// Finished, but the real-time feed couldn't be used.
        case unavailable(detail: String)
        /// Not needed: the agency has no real-time link.
        case skipped(detail: String)
    }

    struct Step: Identifiable, Equatable {
        /// In order: the step's index in `steps`.
        enum Kind: Int { case download, build, realtime }
        let id: Kind
        let title: String
        var state: StepState = .waiting
    }

    enum Phase: Equatable {
        case running
        case finished
        case failed(message: String)
        case canceled
    }

    let config: FeedConfig
    private(set) var steps: [Step] = SetupModel.freshSteps()
    private(set) var phase: Phase = .running
    /// Canceled too late: the core had already built the map and finished.
    private(set) var finishedDespiteCancel = false

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let locale: Locale
    @ObservationIgnored private var downloadedBytes: UInt64?
    /// `run` is under way (a double tap on Try Again).
    @ObservationIgnored private var isRunning = false

    init(config: FeedConfig, service: any PocketService, locale: Locale = .current) {
        self.config = config
        self.service = service
        self.locale = locale
    }

    /// "King County Metro · Seattle" for the preset, else the feed's host.
    var kicker: String {
        if config == seattlePreset() { return "King County Metro · Seattle" }
        return URL(string: config.staticUrl)?.host() ?? config.staticUrl
    }

    /// Runs setup (again, after a failure) until it finishes, fails, or is
    /// canceled.
    func run() async {
        // Canceled before it began, or already running.
        guard phase != .canceled, !isRunning else { return }
        isRunning = true
        defer { isRunning = false }
        steps = Self.freshSteps()
        downloadedBytes = nil
        phase = .running
        let (stream, continuation) = AsyncStream<SetupProgress>.makeStream()
        // Reports arrive on the setup thread; the stream keeps their order
        // and brings them to the main actor.
        let reports = Task { @MainActor in
            for await progress in stream { self.apply(progress) }
        }
        do {
            _ = try await service.setup(config: config) { continuation.yield($0) }
            continuation.finish()
            await reports.value
            if phase == .running {
                phase = .finished
            } else if phase == .canceled {
                finishedDespiteCancel = true
            }
        } catch {
            continuation.finish()
            await reports.value
            if phase == .running { phase = .failed(message: riderMessage(for: error)) }
        }
    }

    /// Once the map is built, the core finishes setup even if canceled, so
    /// Cancel is only offered before then.
    var canCancel: Bool {
        guard phase == .running else { return false }
        if case .done = steps[Step.Kind.build.rawValue].state { return false }
        return true
    }

    /// Stops setup; the previous agency (if any) stays as it was.
    func cancel() {
        guard canCancel else { return }
        phase = .canceled
        service.cancelSetup()
    }

    /// One line for the step under way: "Downloading the schedule · 4.2 of
    /// 10.8 MB", "Building the stop map · 40%".
    var statusLine: String {
        for step in steps {
            guard case let .active(detail, fraction) = step.state else { continue }
            if step.id == .build, let fraction {
                return "\(step.title) · \(fraction.formatted(.percent.precision(.fractionLength(0)).locale(locale)))"
            }
            return "\(step.title) · \(detail)"
        }
        return "Starting…"
    }

    func apply(_ progress: SetupProgress) {
        switch progress {
        case let .downloading(bytes, total):
            downloadedBytes = bytes
            if let total, total > 0 {
                set(.download, .active(
                    detail: "\(megabytes(bytes)) of \(megabytes(total)) MB",
                    fraction: min(1, Double(bytes) / Double(total))
                ))
            } else {
                set(.download, .active(detail: "\(megabytes(bytes)) MB", fraction: nil))
            }
        case let .building(fraction):
            finishDownload()
            set(.build, .active(detail: "Placing stops on the map", fraction: fraction))
        case let .built(stops):
            finishDownload()
            set(.build, .done(detail: "\(stops.formatted(.number.locale(locale))) stops"))
        case .checkingRealtime:
            set(.realtime, .active(detail: "Contacting the trip updates feed", fraction: nil))
        case let .realtimeChecked(status):
            switch status {
            case .available:
                set(.realtime, .done(detail: "Live updates are coming in"))
            case let .unavailable(message):
                set(.realtime, .unavailable(detail: message))
            case .notConfigured:
                set(.realtime, .skipped(detail: "No real-time link, so times will come from the schedule"))
            }
        }
    }

    private func finishDownload() {
        if case .done = steps[Step.Kind.download.rawValue].state { return }
        let detail = downloadedBytes.map { "\(megabytes($0)) MB downloaded" } ?? "Downloaded"
        set(.download, .done(detail: detail))
    }

    private func set(_ kind: Step.Kind, _ state: StepState) {
        steps[kind.rawValue].state = state
    }

    private func megabytes(_ bytes: UInt64) -> String {
        (Double(bytes) / 1_000_000).formatted(.number.precision(.fractionLength(1)).locale(locale))
    }

    private static func freshSteps() -> [Step] {
        [
            Step(id: .download, title: "Downloading the schedule"),
            Step(id: .build, title: "Building the stop map"),
            Step(id: .realtime, title: "Checking real-time"),
        ]
    }
}
