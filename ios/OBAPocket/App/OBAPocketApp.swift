import SwiftUI
import WidgetKit

@main
struct OBAPocketApp: App {
    @State private var app: AppModel?
    @State private var startupProblem: String?
    /// A link (the widget's) that came before the app model was made.
    @State private var pendingLink: URL?

    var body: some Scene {
        WindowGroup {
            Group {
                if let app {
                    RootView(app: app)
                } else if let startupProblem {
                    ContentUnavailableView {
                        Label {
                            Text("OneBusAway Pocket can’t start", comment: "Shown if the app can’t open its storage. Keep “OneBusAway Pocket” as is.")
                        } icon: {
                            Image(systemName: "exclamationmark.triangle")
                        }
                    } description: {
                        Text(startupProblem)
                    }
                }
            }
            .tint(.accentColor)
            .onOpenURL { url in
                if let app {
                    Task { await app.open(url) }
                } else {
                    pendingLink = url
                }
            }
            .task {
                guard app == nil else { return }
                do {
                    let app = try Self.makeApp()
                    self.app = app
                    if let pendingLink {
                        self.pendingLink = nil
                        await app.open(pendingLink)
                    }
                    await app.start()
                } catch {
                    startupProblem = riderMessage(for: error)
                }
            }
        }
    }

    /// The live app, or with `-demo` (UI tests) made-up Seattle data and
    /// saved stops that start empty on every launch.
    private static func makeApp() throws -> AppModel {
        if ProcessInfo.processInfo.arguments.contains("-demo") {
            let defaults = UserDefaults(suiteName: "demo")!
            defaults.removePersistentDomain(forName: "demo")
            return AppModel(service: DemoPocketService(), savedStops: SavedStops(defaults: defaults))
        }
        let reloadWidgets = { WidgetCenter.shared.reloadAllTimelines() }
        let directories = try StorageLocation.pocketDirectories()
        let saved = StorageLocation.savedStopsDefaults()
        let app = AppModel(
            service: try LivePocketService(work: directories.work, shared: directories.shared),
            savedStops: SavedStops(defaults: saved.defaults, onChange: reloadWidgets),
            reloadWidgets: reloadWidgets,
            backgroundTime: uiKitBackgroundTime,
            updateDefaults: .standard
        )
        // Each reload costs the widget a real-time fetch: only if its data
        // just moved into the App Group (the app reloads it on each change).
        if directories.moved || saved.moved { reloadWidgets() }
        return app
    }
}
