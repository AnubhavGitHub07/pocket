import Foundation

/// Where the app and its widget keep their data: the one place that decides.
///
/// - Application Support/Pocket, the app's own: setup's working files (the
///   download, the database while it's built, `setup.lock`).
/// - Pocket in the App Group container, shared with the widget: only the
///   finished schedule (`feed-<id>.sqlite`, or `feed.sqlite` from earlier
///   versions) and its links (`state.json`), each written whole. Nothing
///   there is ever locked, since iOS kills a suspended app that holds a
///   lock in a shared container (0xdead10cc).
/// - Saved stops: the App Group's defaults.
/// - Feed API keys: the Keychain, in the App Group's access group.
enum StorageLocation {
    static let appGroup = "group.org.onebusaway.pocket"

    /// Where the app and widget share Keychain items: the App Group, or the
    /// app's own if the App Group isn't available.
    static var keychainAccessGroup: String? {
        sharedPocketDirectory == nil ? nil : appGroup
    }

    /// The shared Pocket directory, or nil if the App Group isn't available
    /// (a build without the entitlement). Not created: the widget only
    /// reads it.
    static var sharedPocketDirectory: URL? {
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup)?
            .appending(path: "Pocket", directoryHint: .isDirectory)
    }

    /// The app's two directories for `Pocket`, created, with an install
    /// from before the widget moved into them.
    /// `moved`: an old install's schedule just moved where the widget reads.
    static func pocketDirectories() throws -> (work: URL, shared: URL, moved: Bool) {
        let support = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask,
            appropriateFor: nil, create: true
        )
        let work = support.appending(path: "Pocket", directoryHint: .isDirectory)
        // Without the App Group the widget can't see the schedule, but the
        // app still works.
        let shared = sharedPocketDirectory ?? work
        for dir in [work, shared] {
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            // The database can be rebuilt from the feed: keep it out of backups.
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            var marked = dir
            try? marked.setResourceValues(values)
        }
        // Retried at the next launch: a failure mustn't keep the app from
        // opening.
        let moved = shared != work && (try? migrateLegacyInstall(work: work, shared: shared)) == true
        return (work, shared, moved)
    }

    /// Moves the schedule and links of an install from before the widget
    /// (both in `work`) into `shared`, the database first: the links are
    /// what make it set up. Safe to run again after being interrupted, and
    /// at every launch. Call before opening `Pocket`, so nothing is using
    /// the files; the widget never writes them. True if it moved them (the
    /// widget should look again).
    @discardableResult
    static func migrateLegacyInstall(work: URL, shared: URL) throws -> Bool {
        let fm = FileManager.default
        let oldLinks = work.appending(path: "state.json")
        // A database in `work` without links is a newer setup's, built but
        // not yet moved: the core clears it.
        guard fm.fileExists(atPath: oldLinks.path(percentEncoded: false)) else { return false }
        let oldDB = work.appending(path: "feed.sqlite")
        let newLinks = shared.appending(path: "state.json")
        if fm.fileExists(atPath: newLinks.path(percentEncoded: false)) {
            // Already set up in the new place: these are stale copies.
            try? fm.removeItem(at: oldDB)
            try fm.removeItem(at: oldLinks)
            return false
        }
        if fm.fileExists(atPath: oldDB.path(percentEncoded: false)) {
            let newDB = shared.appending(path: "feed.sqlite")
            try? fm.removeItem(at: newDB)
            try fm.moveItem(at: oldDB, to: newDB)
        }
        try fm.moveItem(at: oldLinks, to: newLinks)
        return true
    }

    /// Where saved stops live: the App Group's defaults, with any saved
    /// before the widget moved there (`moved`: just now).
    static func savedStopsDefaults() -> (defaults: UserDefaults, moved: Bool) {
        let shared = sharedDefaults
        let moved = shared != .standard && SavedStops.migrate(from: .standard, to: shared)
        return (shared, moved)
    }

    /// The App Group's defaults, as the widget reads them (no migrating).
    static var sharedDefaults: UserDefaults {
        UserDefaults(suiteName: appGroup) ?? .standard
    }
}
