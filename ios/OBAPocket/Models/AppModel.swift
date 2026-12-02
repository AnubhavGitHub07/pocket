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
    /// The last Settings opened: reopened as is while its Update Now runs.
    @ObservationIgnored private var lastSettings: SettingsModel?
    /// The "Want more?" sheet.
    var showsWantMore = false
    private(set) var problem: String?
    /// Change Agency is deleting the schedule: don't start an update.
    private(set) var isChangingAgency = false

    @ObservationIgnored private(set) var setupTask: Task<Void, Never>?
    /// Undoes a canceled setup that finished anyway.
    @ObservationIgnored private(set) var cleanupTask: Task<Void, Never>?
    /// `showMap` is under way (a double tap on Show the Map).
    @ObservationIgnored private var showingMap = false
    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let savedStops: SavedStops
    @ObservationIgnored private let sleep: Sleep
    @ObservationIgnored private let now: () -> Date
    /// Times in the agency's time zone; set when the map shows.
    @ObservationIgnored private(set) var formatter: ArrivalFormatter
    @ObservationIgnored private let locale: Locale
    /// Where Cancel on "Building your map" goes back to.
    @ObservationIgnored private var setupOrigin: Screen = .welcome
    @ObservationIgnored private var feedConfig: FeedConfig?
    /// Tells the widget the schedule changed (`WidgetCenter` in the app).
    @ObservationIgnored private let reloadWidgets: () -> Void
    /// A stop a link asked for before the map showed.
    @ObservationIgnored private var linkedStopID: String?

    init(
        service: any PocketService,
        savedStops: SavedStops,
        sleep: @escaping Sleep = realSleep,
        now: @escaping () -> Date = Date.init,
        locale: Locale = .current,
        reloadWidgets: @escaping () -> Void = {}
    ) {
        self.service = service
        self.savedStops = savedStops
        self.sleep = sleep
        self.now = now
        self.locale = locale
        self.reloadWidgets = reloadWidgets
        formatter = ArrivalFormatter(locale: locale)
    }

    func start() async {
        if await service.isSetUp() {
            await showMap()
        } else {
            // A link (a widget showing a schedule since deleted) has no stop
            // to show, and mustn't open one in the agency set up next.
            linkedStopID = nil
            screen = .welcome
        }
    }

    /// Whether the agency is King County Metro, which already has a full
    /// OneBusAway (Want more? says so). Before setup, Welcome offers it; on
    /// the map with the agency's links unreadable, don't claim it's Seattle.
    var isSeattle: Bool {
        if let feedConfig { return feedConfig == seattlePreset() }
        return map == nil
    }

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
        // Cancel is hidden once the map is built, but progress reaches the
        // screen a moment late and the core's final indexing can't be
        // interrupted, so a cancel can still come too late. The rider asked
        // to stop: undo it, unless they've started another setup since
        // (setup is only offered when not set up). A tap that lands just
        // after the map is built doesn't cancel at all, and finishes too.
        let running = setupTask
        cleanupTask = Task {
            await running?.value
            let finished = canceled.finishedDespiteCancel || canceled.phase == .finished
            guard finished, setup == nil, screen != .map else { return }
            try? await service.reset()
            reloadWidgets()
        }
    }

    func retrySetup() {
        guard let setup else { return }
        setupTask = Task { await run(setup) }
    }

    /// Runs `setup`, then tells the widget if it finished.
    private func run(_ setup: SetupModel) async {
        await setup.run()
        if setup.phase == .finished || setup.finishedDespiteCancel { reloadWidgets() }
    }

    private func startSetup(_ config: FeedConfig, from origin: Screen) {
        setupOrigin = origin
        let setup = SetupModel(config: config, service: service, locale: locale)
        self.setup = setup
        screen = .building
        // A canceled setup's undo may be resetting: let it finish first, or
        // the reset would cancel this setup.
        let cleanup = cleanupTask
        setupTask = Task {
            await cleanup?.value
            await run(setup)
        }
    }

    // MARK: The map

    /// Shows the map, in the agency's time zone.
    func showMap() async {
        guard !showingMap else { return }
        showingMap = true
        defer { showingMap = false }
        let status = try? await service.feedStatus()
        if let config = status?.config {
            feedConfig = config
        } else {
            feedConfig = await service.savedConfig()
        }
        formatter = ArrivalFormatter(status: status, locale: locale)
        let map = MapModel(
            service: service, savedStops: savedStops,
            formatter: formatter,
            sleep: sleep, now: now
        )
        self.map = map
        setup = nil
        screen = .map
        await map.load()
        if let linkedStopID {
            self.linkedStopID = nil
            await map.open(linkedStopID)
        }
    }

    // MARK: Links

    /// Opens a link into the app (the widget's): selects its stop on the
    /// map, closing anything over it. A link that launched the app waits
    /// for the map; before setup there's no stop to show.
    func open(_ url: URL) async {
        guard let stopID = PocketLink.stopID(in: url) else { return }
        guard let map, screen == .map else {
            if screen == .launching { linkedStopID = stopID }
            return
        }
        settings = nil
        showsWantMore = false
        await map.open(stopID)
    }

    func arrivalsModel(for stop: StopSummary) -> ArrivalsModel {
        ArrivalsModel(
            stop: stop, service: service, savedStops: savedStops,
            formatter: formatter,
            sleep: sleep, now: now
        )
    }

    // MARK: Settings

    func openSettings() {
        problem = nil
        // Reopened as is while Update Now runs, or to show why it failed.
        if let lastSettings, lastSettings.isUpdating || lastSettings.updateFailure != nil {
            settings = lastSettings
            return
        }
        let settings = SettingsModel(service: service, now: now, locale: locale)
        settings.onUpdated = { [weak self] in
            self?.reloadWidgets()
            Task { await self?.map?.load() }
        }
        self.settings = settings
        lastSettings = settings
    }

    /// "Change Agency (Start Over)": deletes the schedule and saved stops.
    func changeAgency() async {
        guard !isChangingAgency else { return }
        isChangingAgency = true
        defer { isChangingAgency = false }
        problem = nil
        do {
            try await service.reset()
        } catch {
            problem = riderMessage(for: error, locale: locale)
            return
        }
        savedStops.removeAll()
        settings = nil
        lastSettings = nil
        map = nil
        feedConfig = nil
        feedForm = FeedForm()
        screen = .welcome
    }
}
