import CoreLocation
import Observation

/// Finds the rider, asking for When In Use location only when they tap the
/// locate button or "Show Stops Near Me".
@MainActor
@Observable
final class LocationPermission: NSObject, CLLocationManagerDelegate {
    enum Status {
        case notAsked, allowed
        /// The rider said no: they can allow it in Settings.
        case denied
        /// Screen Time or the device's manager turned it off: the rider
        /// can't change it in Settings.
        case restricted
    }

    private(set) var status: Status

    @ObservationIgnored private let manager = CLLocationManager()
    /// Waiting for a location: called once with it, or when none comes.
    @ObservationIgnored private var waiting: (found: (CLLocationCoordinate2D) -> Void, failed: () -> Void)?

    override init() {
        status = Self.status(of: manager.authorizationStatus)
        super.init()
        manager.delegate = self
        manager.desiredAccuracy = kCLLocationAccuracyHundredMeters
    }

    /// Finds the rider once, asking for permission first if needed, and
    /// calls `found` with where they are, or `failed` if the iPhone couldn't
    /// tell. Does nothing if the rider said no or location is restricted
    /// (check `status` for that).
    func locate(found: @escaping (CLLocationCoordinate2D) -> Void, failed: @escaping () -> Void) {
        switch status {
        case .allowed:
            // One lookup at a time: a second tap waits for the first's answer.
            let asking = waiting != nil
            waitForLocation(found: found, failed: failed)
            if !asking { manager.requestLocation() }
        case .notAsked:
            waitForLocation(found: found, failed: failed)
            manager.requestWhenInUseAuthorization()
        case .denied, .restricted:
            break
        }
    }

    /// The next location (or failure) goes to these, once.
    func waitForLocation(found: @escaping (CLLocationCoordinate2D) -> Void, failed: @escaping () -> Void) {
        waiting = (found, failed)
    }

    // The manager was made on the main thread, so it calls back there.

    nonisolated func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let authorization = manager.authorizationStatus
        MainActor.assumeIsolated {
            status = Self.status(of: authorization)
            switch status {
            case .allowed where waiting != nil: self.manager.requestLocation()
            // The rider just said no: nothing to report.
            case .denied, .restricted: waiting = nil
            default: break
            }
        }
    }

    nonisolated func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let coordinate = locations.last?.coordinate else { return }
        MainActor.assumeIsolated {
            let found = waiting?.found
            waiting = nil
            found?(coordinate)
        }
    }

    nonisolated func locationManager(_ manager: CLLocationManager, didFailWithError error: any Error) {
        // Location turned off mid-request: the next tap gives that advice.
        let denied = (error as? CLError)?.code == .denied
        MainActor.assumeIsolated {
            let failed = waiting?.failed
            waiting = nil
            if !denied { failed?() }
        }
    }

    static func status(of authorization: CLAuthorizationStatus) -> Status {
        switch authorization {
        case .authorizedWhenInUse, .authorizedAlways: .allowed
        case .denied: .denied
        case .restricted: .restricted
        default: .notAsked
        }
    }
}
