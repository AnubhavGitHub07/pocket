import Foundation
import Observation
import OBAPocketCore

/// Sleeps for a duration; injected so tests needn't wait.
typealias Sleep = @Sendable (Duration) async throws -> Void

let realSleep: Sleep = { try await Task.sleep(for: $0) }

/// Asks iOS for time to keep working once the app leaves the screen.
/// `expired` is called if the time runs out (iOS is about to suspend the
/// app); call the function returned when the work is done. Injected so
/// tests can expire it.
typealias BackgroundTime = @MainActor (_ expired: @escaping @MainActor () -> Void) -> @MainActor () -> Void

/// No background time: for tests and previews.
let noBackgroundTime: BackgroundTime = { _ in {} }

/// Something VoiceOver should say once. `id` (unique across setups) tells
/// two of the same apart.
struct Announcement: Equatable {
    let id: Int
    let text: String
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
    private(set) var steps: [Step] = []
    private(set) var phase: Phase = .running
    /// Canceled too late: the core had already built the map and finished.
    private(set) var finishedDespiteCancel = false
    /// The latest news for VoiceOver: a step starting, then the map ready or
    /// why setup failed. Not every percent.
    private(set) var announcement: Announcement?

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let locale: Locale
    @ObservationIgnored private let backgroundTime: BackgroundTime
    /// iOS suspended the app during this attempt: its download may have
    /// broken through no fault of the feed.
    @ObservationIgnored private var wasSuspended = false
    @ObservationIgnored private var downloadedBytes: UInt64?
    /// `run` is under way (a double tap on Try Again).
    @ObservationIgnored private var isRunning = false

    /// Times setup starts again, unasked, after failing once iOS suspended
    /// it.
    static let retriesAfterSuspension = 2

    init(
        config: FeedConfig,
        service: any PocketService,
        locale: Locale = .current,
        backgroundTime: @escaping BackgroundTime = noBackgroundTime
    ) {
        self.config = config
        self.service = service
        self.locale = locale
        self.backgroundTime = backgroundTime
        steps = freshSteps()
    }

    /// "King County Metro · Seattle" for the preset, else the feed's host.
    var kicker: String {
        if config == seattlePreset() {
            return locale.text(Words("King County Metro · Seattle", comment: "The ready-made agency: the agency’s name, then its city. Use the agency’s usual name in your language, if it has one."))
        }
        return URL(string: config.staticUrl)?.host() ?? config.staticUrl
    }

    /// Runs setup (again, after a failure) until it finishes, fails, or is
    /// canceled. Keeps going for a while once the rider leaves the app; if
    /// iOS suspends it anyway and the download breaks, starts again when
    /// the app is back rather than calling that a failure.
    func run() async {
        // Canceled before it began, or already running.
        guard phase != .canceled, !isRunning else { return }
        isRunning = true
        defer { isRunning = false }
        var retries = Self.retriesAfterSuspension
        while true {
            wasSuspended = false
            let endBackgroundTime = backgroundTime { [weak self] in self?.wasSuspended = true }
            let retry = await attempt(retryIfSuspended: retries > 0)
            endBackgroundTime()
            guard retry else { return }
            retries -= 1
        }
    }

    /// One try at setup. True if it failed after iOS suspended it and
    /// should start again (with `retryIfSuspended`).
    private func attempt(retryIfSuspended: Bool) async -> Bool {
        steps = freshSteps()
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
                announce(locale.text(Words("Your map is ready.", comment: "VoiceOver, when setup finishes.")))
            } else if phase == .canceled {
                finishedDespiteCancel = true
            }
        } catch {
            continuation.finish()
            await reports.value
            if phase == .running, wasSuspended, retryIfSuspended {
                return true
            }
            if phase == .running {
                let message = riderMessage(for: error, locale: locale)
                phase = .failed(message: message)
                announce(message)
            }
        }
        return false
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

    /// One line for the step under way: "Downloading the schedule · 4.2 MB
    /// of 10.8 MB", "Building the stop map · 40%".
    var statusLine: String {
        for step in steps {
            guard case let .active(detail, fraction) = step.state else { continue }
            let title = step.title
            if step.id == .build, let fraction {
                let percent = fraction.formatted(.percent.precision(.fractionLength(0)).locale(locale))
                return locale.text(Words("\(title) · \(percent)", comment: "Settings, while updating: the step under way, then how far along it is (40%)."))
            }
            return locale.text(Words("\(title) · \(detail)", comment: "Settings, while updating: the step under way, then its progress (“4.2 MB of 10.8 MB”)."))
        }
        return locale.text(Words("Starting…", comment: "Settings: an update is about to begin."))
    }

    func apply(_ progress: SetupProgress) {
        switch progress {
        case let .downloading(bytes, total):
            downloadedBytes = bytes
            let sofar = locale.fileSize(bytes)
            if let total, total > 0 {
                let all = locale.fileSize(total)
                set(.download, .active(
                    detail: locale.text(Words("\(sofar) of \(all)", comment: "Download progress: “4.2 MB of 10.8 MB”.")),
                    fraction: min(1, Double(bytes) / Double(total))
                ))
            } else {
                set(.download, .active(detail: sofar, fraction: nil))
            }
        case let .building(fraction):
            finishDownload()
            set(.build, .active(detail: locale.text(Words("Placing stops on the map", comment: "Setup: what building the stop map is doing.")), fraction: fraction))
        case let .built(stops):
            finishDownload()
            set(.build, .done(detail: locale.text(Words("\(Int(stops)) stops", comment: "Setup: how many stops the map has, such as 6,268 stops."))))
        case .checkingRealtime:
            set(.realtime, .active(detail: locale.text(Words("Contacting the trip updates feed", comment: "Setup: checking the agency’s real-time feed.")), fraction: nil))
        case let .realtimeChecked(status):
            switch status {
            case .available:
                set(.realtime, .done(detail: locale.text(Words("Live updates are coming in", comment: "Setup: the real-time feed works."))))
            case let .unavailable(message):
                set(.realtime, .unavailable(detail: realtimeProblem(message, locale: locale)))
            case .notConfigured:
                set(.realtime, .skipped(detail: locale.text(Words("No real-time link, so times will come from the schedule", comment: "Setup: the agency gave no real-time feed."))))
            }
        }
    }

    private func finishDownload() {
        if case .done = steps[Step.Kind.download.rawValue].state { return }
        let detail = downloadedBytes.map {
            let size = locale.fileSize($0)
            return locale.text(Words("\(size) downloaded", comment: "Setup: the schedule’s download size, such as “10.8 MB downloaded”."))
        } ?? locale.text(Words("Downloaded", comment: "Setup: the schedule finished downloading."))
        set(.download, .done(detail: detail))
    }

    private func set(_ kind: Step.Kind, _ state: StepState) {
        let step = steps[kind.rawValue]
        if case .active = state, !step.isActive {
            announce(step.title)
        }
        steps[kind.rawValue].state = state
    }

    /// Shared by every SetupModel, so a later Update Now's announcement
    /// never equals an earlier one's and goes unsaid.
    private static var lastAnnouncementID = 0

    private func announce(_ text: String) {
        Self.lastAnnouncementID += 1
        announcement = Announcement(id: Self.lastAnnouncementID, text: text)
    }

    private func freshSteps() -> [Step] {
        [
            Step(id: .download, title: locale.text(Words("Downloading the schedule", comment: "Setup step."))),
            Step(id: .build, title: locale.text(Words("Building the stop map", comment: "Setup step."))),
            Step(id: .realtime, title: locale.text(Words("Checking real-time", comment: "Setup step: checking the agency’s real-time feed."))),
        ]
    }
}

extension SetupModel.Step {
    var isActive: Bool {
        if case .active = state { return true }
        return false
    }
}
