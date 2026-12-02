import SwiftUI

@main
struct OBAPocketApp: App {
    @State private var app: AppModel?
    @State private var startupProblem: String?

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
            .task {
                guard app == nil else { return }
                do {
                    let app = try Self.makeApp()
                    self.app = app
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
        return AppModel(
            service: try LivePocketService(dataDirectory: StorageLocation.pocketDataDirectory()),
            savedStops: SavedStops(defaults: StorageLocation.savedStopsDefaults)
        )
    }
}
