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
    /// Called after every change (not a removeAll with nothing to forget):
    /// the app reloads the widget, which costs it a real-time fetch.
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
    /// Group's defaults. True if it moved them (the widget should look).
    @discardableResult
    nonisolated static func migrate(from old: UserDefaults, to new: UserDefaults) -> Bool {
        guard let saved = old.stringArray(forKey: key) else { return false }
        defer { old.removeObject(forKey: key) }
        guard new.object(forKey: key) == nil else { return false }
        new.set(saved, forKey: key)
        return true
    }

    func contains(_ id: String) -> Bool { ids.contains(id) }

    /// Saves `id` at the end of the list, or unsaves it.
    func toggle(_ id: String) {
        if let index = ids.firstIndex(of: id) {
            ids.remove(at: index)
        } else {
            // Even added after others, it may be a widget's chosen stop
            // saved again, or stand in for saved stops that left the
            // schedule: the app can't tell, so it always tells.
            ids.append(id)
        }
        defaults.set(ids, forKey: Self.key)
        onChange()
    }

    /// Forgets every stop (Change Agency: the old stops mean nothing now).
    /// True if it told `onChange` (there were stops to forget).
    @discardableResult
    func removeAll() -> Bool {
        let hadAny = !ids.isEmpty
        ids = []
        defaults.removeObject(forKey: Self.key)
        if hadAny { onChange() }
        return hadAny
    }
}
