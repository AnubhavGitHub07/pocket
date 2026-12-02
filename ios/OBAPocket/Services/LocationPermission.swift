import CoreLocation
import Observation

/// Asks for When In Use location, only when the rider taps the locate
/// button or "Show Stops Near Me".
@MainActor
@Observable
final class LocationPermission: NSObject, CLLocationManagerDelegate {
    enum Status { case notAsked, allowed, denied }

    private(set) var status: Status

    @ObservationIgnored private let manager = CLLocationManager()
    @ObservationIgnored private var onAllowed: (() -> Void)?

    override init() {
        status = Self.status(of: manager.authorizationStatus)
        super.init()
        manager.delegate = self
    }

    /// Runs `action` once location is allowed, asking first if needed.
    /// Does nothing if the rider said no (check `status` for that).
    func whenAllowed(_ action: @escaping () -> Void) {
        switch status {
        case .allowed:
            action()
        case .notAsked:
            onAllowed = action
            manager.requestWhenInUseAuthorization()
        case .denied:
            break
        }
    }

    nonisolated func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let authorization = manager.authorizationStatus
        // The manager was made on the main thread, so it calls back there.
        MainActor.assumeIsolated {
            status = Self.status(of: authorization)
            if status == .allowed {
                onAllowed?()
                onAllowed = nil
            } else if status == .denied {
                onAllowed = nil
            }
        }
    }

    private static func status(of authorization: CLAuthorizationStatus) -> Status {
        switch authorization {
        case .authorizedWhenInUse, .authorizedAlways: .allowed
        case .denied, .restricted: .denied
        default: .notAsked
        }
    }
}
