import UIKit

/// iOS's background time (`beginBackgroundTask`): about half a minute to
/// keep a download going after the rider leaves the app. Ended when the
/// work finishes or the time runs out, whichever is first; iOS kills an
/// app that keeps it past its expiry.
let uiKitBackgroundTime: BackgroundTime = { expired in
    let task = BackgroundTask()
    task.id = UIApplication.shared.beginBackgroundTask(withName: "Building the map") {
        // iOS calls this on the main thread.
        MainActor.assumeIsolated {
            expired()
            task.end()
        }
    }
    return { task.end() }
}

@MainActor
private final class BackgroundTask {
    var id = UIBackgroundTaskIdentifier.invalid

    func end() {
        guard id != .invalid else { return }
        UIApplication.shared.endBackgroundTask(id)
        id = .invalid
    }
}
