import Foundation
import OBAPocketCore
import Testing
@testable import OBAPocket

/// Moving an install from before the widget (everything in Application
/// Support/Pocket) to the App Group layout.
struct StorageLocationTests {
    let root: URL
    let work: URL
    let shared: URL

    init() throws {
        root = FileManager.default.temporaryDirectory.appending(path: "storage-\(UUID().uuidString)")
        work = root.appending(path: "work")
        shared = root.appending(path: "shared")
        try FileManager.default.createDirectory(at: work, withIntermediateDirectories: true)
        try FileManager.default.createDirectory(at: shared, withIntermediateDirectories: true)
    }

    func write(_ text: String, _ dir: URL, _ name: String) throws {
        try Data(text.utf8).write(to: dir.appending(path: name))
    }

    func read(_ dir: URL, _ name: String) -> String? {
        (try? Data(contentsOf: dir.appending(path: name))).map { String(decoding: $0, as: UTF8.self) }
    }

    @Test func movesAnOldInstallsScheduleAndLinksToTheSharedDirectory() throws {
        try write("db", work, "feed.sqlite")
        try write("links", work, "state.json")
        try write("", work, "setup.lock")
        // Moved: the widget should look again.
        #expect(try StorageLocation.migrateLegacyInstall(work: work, shared: shared))
        #expect(read(shared, "feed.sqlite") == "db")
        #expect(read(shared, "state.json") == "links")
        #expect(read(work, "feed.sqlite") == nil)
        #expect(read(work, "state.json") == nil)
        // Setup's lock stays in the app's own directory.
        #expect(read(work, "setup.lock") == "")
        #expect(read(shared, "setup.lock") == nil)
    }

    @Test func finishesAMoveThatWasInterrupted() throws {
        // Killed after moving the database, before the links.
        try write("db", shared, "feed.sqlite")
        try write("links", work, "state.json")
        try StorageLocation.migrateLegacyInstall(work: work, shared: shared)
        #expect(read(shared, "feed.sqlite") == "db")
        #expect(read(shared, "state.json") == "links")
        #expect(read(work, "state.json") == nil)
    }

    @Test func neverReplacesTheSharedSetup() throws {
        try write("new db", shared, "feed.sqlite")
        try write("new links", shared, "state.json")
        try write("old db", work, "feed.sqlite")
        try write("old links", work, "state.json")
        // Nothing the widget reads changed.
        #expect(try !StorageLocation.migrateLegacyInstall(work: work, shared: shared))
        #expect(read(shared, "feed.sqlite") == "new db")
        #expect(read(shared, "state.json") == "new links")
        #expect(read(work, "state.json") == nil)
        #expect(read(work, "feed.sqlite") == nil)
    }

    @Test func nothingToMoveIsFine() throws {
        #expect(try !StorageLocation.migrateLegacyInstall(work: work, shared: shared))
        try write("db", shared, "feed.sqlite")
        try write("links", shared, "state.json")
        #expect(try !StorageLocation.migrateLegacyInstall(work: work, shared: shared))
        #expect(read(shared, "state.json") == "links")
    }

    /// A schedule built but not yet moved by a newer setup isn't an old
    /// install: without links beside it, it's left to the core to clear.
    @Test func aDatabaseWithoutLinksIsNotMoved() throws {
        try write("built", work, "feed.sqlite")
        try StorageLocation.migrateLegacyInstall(work: work, shared: shared)
        #expect(read(shared, "feed.sqlite") == nil)
    }

    @Test func movedSavedStopsToTheSharedDefaultsOnce() {
        let old = UserDefaults.ephemeral()
        let shared = UserDefaults.ephemeral()
        old.set(["431", "575"], forKey: "savedStopIDs")
        #expect(SavedStops.migrate(from: old, to: shared))
        #expect(shared.stringArray(forKey: "savedStopIDs") == ["431", "575"])
        #expect(old.object(forKey: "savedStopIDs") == nil)
        // A later list in the shared defaults is never replaced.
        old.set(["1"], forKey: "savedStopIDs")
        #expect(!SavedStops.migrate(from: old, to: shared))
        #expect(shared.stringArray(forKey: "savedStopIDs") == ["431", "575"])
        #expect(old.object(forKey: "savedStopIDs") == nil)
    }

    @Test func movingNoSavedStopsLeavesNone() {
        let shared = UserDefaults.ephemeral()
        #expect(!SavedStops.migrate(from: .ephemeral(), to: shared))
        #expect(shared.object(forKey: "savedStopIDs") == nil)
    }
}

/// Feed API keys in the Keychain, where the widget can read them too.
struct KeychainSecretStoreTests {
    let store = KeychainSecretStore(
        service: "org.onebusaway.pocket.tests.\(UUID().uuidString)",
        accessGroup: StorageLocation.keychainAccessGroup
    )

    @Test func savesReplacesAndForgets() throws {
        // A failure part way mustn't leave a test item in the Keychain.
        defer { try? store.remove(key: "feed-headers") }
        #expect(try store.get(key: "feed-headers") == nil)
        try store.set(key: "feed-headers", value: #"["k1"]"#)
        #expect(try store.get(key: "feed-headers") == #"["k1"]"#)
        try store.set(key: "feed-headers", value: #"["k2"]"#)
        #expect(try store.get(key: "feed-headers") == #"["k2"]"#)
        try store.remove(key: "feed-headers")
        #expect(try store.get(key: "feed-headers") == nil)
        // Forgetting what isn't there is fine.
        try store.remove(key: "feed-headers")
    }
}
