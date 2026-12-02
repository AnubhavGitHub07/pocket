import Foundation
import Observation
import OBAPocketCore

/// Settings: the feed's status, Update Now, and storage.
@MainActor
@Observable
final class SettingsModel {
    private(set) var agencyName = ""
    private(set) var realtimeLine = ""
    private(set) var scheduleLine = ""
    private(set) var storage = ""
    private(set) var problem: String?
    /// The update in progress, if any.
    private(set) var update: SetupModel?
    /// Why the last update failed.
    private(set) var updateFailure: String?
    /// Called after Update Now succeeds, so the map reloads.
    @ObservationIgnored var onUpdated: () -> Void = {}

    @ObservationIgnored private let service: any PocketService
    @ObservationIgnored private let now: () -> Date
    @ObservationIgnored private let locale: Locale
    @ObservationIgnored private let calendar: Calendar

    init(
        service: any PocketService,
        now: @escaping () -> Date = Date.init,
        locale: Locale = .current,
        calendar: Calendar = .current
    ) {
        self.service = service
        self.now = now
        self.locale = locale
        self.calendar = calendar
    }

    var isUpdating: Bool { update?.phase == .running }

    /// Update Now's progress, or why it failed.
    var updateStatus: String? {
        if let update, update.phase == .running { return progressText(update) }
        return updateFailure
    }

    func load() async {
        do {
            let status = try await service.feedStatus()
            agencyName = status.agencyName
                ?? URL(string: status.config.staticUrl)?.host()
                ?? "Your agency"
            realtimeLine = realtimeText(status.lastRealtime)
            scheduleLine = "Updated \(when(status.importedAt))"
            storage = Int64(clamping: status.storageBytes)
                .formatted(.byteCount(style: .file).locale(locale))
            problem = nil
        } catch {
            problem = riderMessage(for: error)
        }
    }

    /// Downloads the schedule again with the saved links.
    func updateNow() async {
        guard !isUpdating, let config = await service.savedConfig() else { return }
        updateFailure = nil
        let setup = SetupModel(config: config, service: service, locale: locale)
        update = setup
        await setup.run()
        switch setup.phase {
        case let .failed(message): updateFailure = message
        case .finished: onUpdated()
        case .running, .canceled: break
        }
        update = nil
        await load()
    }

    /// "Downloading the schedule · 4.2 of 10.8 MB".
    func progressText(_ setup: SetupModel) -> String? {
        for step in setup.steps {
            guard case let .active(detail, fraction) = step.state else { continue }
            if step.id == .build, let fraction {
                return "\(step.title) · \(fraction.formatted(.percent.precision(.fractionLength(0)).locale(locale)))"
            }
            return "\(step.title) · \(detail)"
        }
        return "Starting…"
    }

    private func realtimeText(_ check: RealtimeCheck?) -> String {
        guard let check else { return "Real-time not checked yet" }
        let checked = Date(unixTime: check.checkedAt)
        let elapsed: String
        // A fetch this second (or a moment ahead of the phone's clock).
        if checked.timeIntervalSince(now()) > -1 {
            elapsed = "just now"
        } else {
            let ago = RelativeDateTimeFormatter()
            ago.locale = locale
            ago.unitsStyle = .full
            elapsed = ago.localizedString(for: checked, relativeTo: now())
        }
        switch check.status {
        case .available: return "Real-time working · fetched \(elapsed)"
        case let .unavailable(message): return "\(message) · checked \(elapsed)"
        case .notConfigured: return "No real-time: times come from the schedule"
        }
    }

    /// "today, 3:12 AM", "yesterday, 3:12 AM", "Nov 21, 3:12 AM".
    private func when(_ unix: Int64) -> String {
        let date = Date(unixTime: unix)
        var time = Date.FormatStyle(date: .omitted, time: .shortened, locale: locale, calendar: calendar)
        time.timeZone = calendar.timeZone
        let day: String
        if calendar.isDate(date, inSameDayAs: now()) {
            day = "today"
        } else if let yesterday = calendar.date(byAdding: .day, value: -1, to: now()),
                  calendar.isDate(date, inSameDayAs: yesterday) {
            day = "yesterday"
        } else {
            var style = Date.FormatStyle(locale: locale, calendar: calendar).month(.abbreviated).day()
            style.timeZone = calendar.timeZone
            day = date.formatted(style)
        }
        return "\(day), \(date.formatted(time))"
    }
}
