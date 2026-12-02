import Foundation

/// Where the app keeps its data. The one place that decides it: PR 4 moves
/// both to an App Group container shared with the widget.
enum AppStorageLocation {
    /// `Pocket`'s directory: the schedule database and feed links. Its own
    /// directory, since `Pocket.reset()` empties it.
    static func pocketDataDirectory() throws -> URL {
        let support = try FileManager.default.url(
            for: .applicationSupportDirectory, in: .userDomainMask,
            appropriateFor: nil, create: true
        )
        let dir = support.appending(path: "Pocket", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        // The database can be rebuilt from the feed: keep it out of backups.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        var marked = dir
        try? marked.setResourceValues(values)
        return dir
    }

    /// Where saved stops live.
    static var savedStopsDefaults: UserDefaults { .standard }
}
