import Foundation
import Observation

/// The stops the rider saved ("My Stops"), in the order they saved them.
///
/// Stored as stop IDs in `defaults`: the App Group's, so the widget reads
/// the same list (`ids(in:)`).
@MainActor
@Observable
final class SavedStops {
    nonisolated static let key = "savedStopIDs"

    private(set) var ids: [String]

    @ObservationIgnored private let defaults: UserDefaults
    /// Called after every change: the app reloads the widget.
    @ObservationIgnored private let onChange: () -> Void

    init(defaults: UserDefaults, onChange: @escaping () -> Void = {}) {
        self.defaults = defaults
        self.onChange = onChange
        ids = Self.ids(in: defaults)
    }

    /// The saved stops in `defaults`, for the widget.
    nonisolated static func ids(in defaults: UserDefaults) -> [String] {
        defaults.stringArray(forKey: key) ?? []
    }

    /// Moves the saved stops from `old` to `new`, unless `new` already has
    /// a list (then `old`'s is stale): once, when they moved to the App
    /// Group's defaults.
    nonisolated static func migrate(from old: UserDefaults, to new: UserDefaults) {
        guard let saved = old.stringArray(forKey: key) else { return }
        if new.object(forKey: key) == nil {
            new.set(saved, forKey: key)
        }
        old.removeObject(forKey: key)
    }

    func contains(_ id: String) -> Bool { ids.contains(id) }

    /// Saves `id` at the end of the list, or unsaves it.
    func toggle(_ id: String) {
        if let index = ids.firstIndex(of: id) {
            ids.remove(at: index)
        } else {
            ids.append(id)
        }
        defaults.set(ids, forKey: Self.key)
        onChange()
    }

    /// Forgets every stop (Change Agency: the old stops mean nothing now).
    func removeAll() {
        ids = []
        defaults.removeObject(forKey: Self.key)
        onChange()
    }
}
