import Foundation
import Observation
import OBAPocketCore

/// The app: which screen is showing, and the models behind each.
@MainActor
@Observable
final class AppModel {
    enum Screen: Equatable {
        /// Checking whether the app is set up.
        case launching
        case welcome
        /// "Your Agency's Feeds".
        case feeds
        /// "Building your map".
        case building
        /// The home screen.
        case map
    }

    private(set) var screen: Screen = .launching
    var feedForm = FeedForm()
    /// The form was submitted with problems: show them.
    private(set) var showsFeedErrors = false
    private(set) var setup: SetupModel?
    private(set) var map: MapModel?
    /// Settings, while it's open.
    var settings: SettingsModel?
    /// The "Want more?" sheet.
    var showsWantMore = false
    private(set) var problem: String?

    @ObservationIgnored private(set) var setupTask: Task<Void, Never>?
    /// Undoes a canceled setup that finished anyway.
    @ObservationIgnored private(set) var cleanupTask: Task<Void, Never>?
    @ObservationIgnored let service: any PocketService
    @ObservationIgnored let savedStops: SavedStops
    @ObservationIgnored let sleep: Sleep
    @ObservationIgnored let now: () -> Date
    @ObservationIgnored private let locale: Locale
    /// Where Cancel on "Building your map" goes back to.
    @ObservationIgnored private var setupOrigin: Screen = .welcome
    @ObservationIgnored private var feedConfig: FeedConfig?

    init(
        service: any PocketService,
        savedStops: SavedStops,
        sleep: @escaping Sleep = realSleep,
        now: @escaping () -> Date = Date.init,
        locale: Locale = .current
    ) {
        self.service = service
        self.savedStops = savedStops
        self.sleep = sleep
        self.now = now
        self.locale = locale
    }

    func start() async {
        if await service.isSetUp() {
            await showMap()
        } else {
            screen = .welcome
        }
    }

    /// Whether the agency is King County Metro, which already has a full
    /// OneBusAway (Want more? says so). Before setup, Welcome offers it.
    var isSeattle: Bool { (feedConfig ?? seattlePreset()) == seattlePreset() }

    // MARK: Setup

    func trySeattle() { startSetup(seattlePreset(), from: .welcome) }

    func showFeedForm() {
        showsFeedErrors = false
        screen = .feeds
    }

    func backToWelcome() { screen = .welcome }

    func submitFeeds() {
        guard let config = feedForm.config else {
            showsFeedErrors = true
            return
        }
        startSetup(config, from: .feeds)
    }

    func cancelSetup() {
        screen = setupOrigin
        guard let canceled = setup else { return }
        canceled.cancel()
        setup = nil
        let running = setupTask
        // Past building the map, the core finishes a setup even when
        // canceled. The rider asked to stop, so undo it, unless they've
        // started another since (setup is only offered when not set up).
        cleanupTask = Task {
            await running?.value
            guard canceled.finishedDespiteCancel, setup == nil, screen != .map else { return }
            try? await service.reset()
        }
    }

    func retrySetup() {
        guard let setup else { return }
        setupTask = Task { await setup.run() }
    }

    private func startSetup(_ config: FeedConfig, from origin: Screen) {
        setupOrigin = origin
        let setup = SetupModel(config: config, service: service, locale: locale)
        self.setup = setup
        screen = .building
        setupTask = Task { await setup.run() }
    }

    // MARK: The map

    /// Shows the map, in the agency's time zone.
    func showMap() async {
        let status = try? await service.feedStatus()
        feedConfig = status?.config
        let zone = status.flatMap { TimeZone(identifier: $0.timezone) } ?? .current
        let map = MapModel(
            service: service, savedStops: savedStops,
            formatter: ArrivalFormatter(timeZone: zone, locale: locale),
            sleep: sleep, now: now
        )
        self.map = map
        setup = nil
        screen = .map
        await map.load()
    }

    func arrivalsModel(for stop: StopSummary) -> ArrivalsModel {
        ArrivalsModel(
            stop: stop, service: service, savedStops: savedStops,
            formatter: map?.formatter ?? ArrivalFormatter(locale: locale),
            sleep: sleep, now: now
        )
    }

    // MARK: Settings

    func openSettings() {
        let settings = SettingsModel(service: service, now: now, locale: locale)
        settings.onUpdated = { [weak self] in
            Task { await self?.map?.load() }
        }
        self.settings = settings
    }

    /// "Change Agency (Start Over)": deletes the schedule and saved stops.
    func changeAgency() async {
        do {
            try await service.reset()
        } catch {
            problem = riderMessage(for: error)
            return
        }
        savedStops.removeAll()
        settings = nil
        map = nil
        feedConfig = nil
        feedForm = FeedForm()
        screen = .welcome
    }
}
