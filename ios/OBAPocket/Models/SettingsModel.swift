import Foundation
import Observation
import OBAPocketCore

/// Settings: the feed's status, Update Now, and storage.
@MainActor
@Observable
final class SettingsModel {
    private(set) var agencyName = ""
    /// The last real-time fetch, as of load.
    private var lastRealtime: RealtimeCheck?
    private var loaded = false
    private(set) var scheduleLine = ""
    private(set) var storage = ""
    private(set) var problem: String?
    /// `problem`, said quietly when it starts: it can come from the reload
    /// after Update Now, which mustn't cut off "Your map is ready."
    private(set) var problemAnnouncement: Announcement?
    /// The update in progress, if any.
    private(set) var update: SetupModel?
    /// Why the last update failed.
    private(set) var updateFailure: String?
    /// The finished update's last announcement (the map ready, or why it
    /// failed), kept after `update` is cleared so VoiceOver still says it.
    private var finishedAnnouncement: Announcement?
    /// Called after Update Now succeeds, so the map reloads; the update
    /// ends once it returns.
    @ObservationIgnored var onUpdated: () async -> Void = {}

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private let locale: Locale
    @ObservationIgnored private let calendar: Calendar
    @ObservationIgnored private let backgroundTime: BackgroundTime

    init(
        service: any PocketService,
        now: @escaping () -> Date = Date.init,
        locale: Locale = .current,
        calendar: Calendar = .current,
        backgroundTime: @escaping BackgroundTime = noBackgroundTime
    ) {
        self.service = service
        self.now = now
        self.locale = locale
        self.calendar = calendar
        self.backgroundTime = backgroundTime
    }

    var isUpdating: Bool { update != nil }

    /// "Real-time working · fetched 2 minutes ago", as of now: read it again
    /// as time passes (the view does, each second) to keep it current.
    var realtimeLine: String { loaded ? realtimeText(lastRealtime) : "" }

    /// Update Now's progress, or why it failed.
    var updateStatus: String? { update?.statusLine ?? updateFailure }

    /// What VoiceOver should say about Update Now: each step, then how it
    /// ended.
    var announcement: Announcement? { update?.announcement ?? finishedAnnouncement }

    func load() async {
        do {
            let status = try await service.feedStatus()
            agencyName = status.agencyName
                ?? URL(string: status.config.staticUrl)?.host()
                ?? locale.text(Words("Your agency", comment: "Settings: stands in for the agency’s name when the feed doesn’t give one."))
            lastRealtime = status.lastRealtime
            loaded = true
            scheduleLine = updatedText(status.importedAt)
            storage = locale.fileSize(status.storageBytes)
            problem = nil
        } catch {
            let message = riderMessage(for: error, locale: locale)
            // Not twice: a failed Update Now has just said these words.
            if message != problem, message != updateFailure {
                problemAnnouncement = Announcement(message, priority: .low)
            }
            problem = message
        }
    }

    /// Downloads the schedule again with the saved links.
    func updateNow() async {
        // Checked again after the await: a second tap may have started one.
        guard !isUpdating, let config = await service.savedConfig(), !isUpdating else { return }
        updateFailure = nil
        finishedAnnouncement = nil
        let setup = SetupModel(config: config, service: service, locale: locale, backgroundTime: backgroundTime)
        update = setup
        await setup.run()
        switch setup.phase {
        case let .failed(message): updateFailure = message
        case .finished: await onUpdated()
        case .running, .canceled: break
        }
        finishedAnnouncement = setup.announcement
        update = nil
        await load()
    }

    private func realtimeText(_ check: RealtimeCheck?) -> String {
        guard let check else {
            return locale.text(Words("Real-time not checked yet", comment: "Settings: the real-time feed hasn’t been fetched yet."))
        }
        let checked = Date(unixTime: check.checkedAt)
        // A fetch this second (or a moment ahead of the phone's clock).
        let justNow = checked.timeIntervalSince(now()) > -1
        let ago = RelativeDateTimeFormatter()
        ago.locale = locale
        ago.unitsStyle = .full
        let elapsed = ago.localizedString(for: checked, relativeTo: now())
        switch check.status {
        case .available:
            return justNow
                ? locale.text(Words("Real-time working · fetched just now", comment: "Settings: the real-time feed works, fetched a moment ago."))
                : locale.text(Words("Real-time working · fetched \(elapsed)", comment: "Settings: the real-time feed works. The variable says when it was fetched, such as “2 minutes ago”."))
        case let .unavailable(reason):
            let problem = realtimeProblem(reason, locale: locale)
            return justNow
                ? locale.text(Words("\(problem) Checked just now.", comment: "Settings: why real-time isn’t working (a sentence), then a second sentence: it was checked a moment ago."))
                : locale.text(Words("\(problem) Checked \(elapsed).", comment: "Settings: why real-time isn’t working (a sentence), then a second sentence saying when it was checked, such as “2 minutes ago”."))
        case .notConfigured:
            return locale.text(Words("No real-time: times come from the schedule", comment: "Settings: the agency has no real-time feed."))
        }
    }

    /// "Updated today, 3:12 AM", "Updated yesterday, 3:12 AM", "Updated Nov
    /// 21, 3:12 AM".
    private func updatedText(_ unix: Int64) -> String {
        let date = Date(unixTime: unix)
        var timeStyle = Date.FormatStyle(date: .omitted, time: .shortened, locale: locale, calendar: calendar)
        timeStyle.timeZone = calendar.timeZone
        let time = date.formatted(timeStyle)
        if calendar.isDate(date, inSameDayAs: now()) {
            return locale.text(Words("Updated today, \(time)", comment: "Settings: when the schedule was downloaded. The variable is a time, such as 3:12 AM."))
        }
        if let yesterday = calendar.date(byAdding: .day, value: -1, to: now()),
           calendar.isDate(date, inSameDayAs: yesterday) {
            return locale.text(Words("Updated yesterday, \(time)", comment: "Settings: when the schedule was downloaded. The variable is a time, such as 3:12 AM."))
        }
        let day = locale.shortDay(date, calendar: calendar)
        return locale.text(Words("Updated \(day), \(time)", comment: "Settings: when the schedule was downloaded. Variables: a date (Nov 21), then a time (3:12 AM)."))
    }
}

/// Identified by instance, for `.sheet(item:)`.
extension SettingsModel: Identifiable {}
