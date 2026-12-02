import Foundation
import Observation

/// The stops the rider saved ("My Stops"), in the order they saved them.
///
/// Stored as stop IDs in `defaults`; PR 4 passes an App Group suite here so
/// the widget can read the same list.
@MainActor
@Observable
final class SavedStops {
    private(set) var ids: [String]

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let key: String

    init(defaults: UserDefaults, key: String = "savedStopIDs") {
        self.defaults = defaults
        self.key = key
        ids = defaults.stringArray(forKey: key) ?? []
    }

    func contains(_ id: String) -> Bool { ids.contains(id) }

    /// Saves `id` at the end of the list, or unsaves it.
    func toggle(_ id: String) {
        if let index = ids.firstIndex(of: id) {
            ids.remove(at: index)
        } else {
            ids.append(id)
        }
        defaults.set(ids, forKey: key)
    }

    /// Forgets every stop (Change Agency: the old stops mean nothing now).
    func removeAll() {
        ids = []
        defaults.removeObject(forKey: key)
    }
}
