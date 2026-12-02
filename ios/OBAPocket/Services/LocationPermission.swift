import CoreLocation
import Observation

/// Finds the rider, asking for When In Use location only when they tap the
/// locate button or "Show Stops Near Me".
@MainActor
@Observable
final class LocationPermission: NSObject, CLLocationManagerDelegate {
    enum Status { case notAsked, allowed, denied }

    private(set) var status: Status

    @ObservationIgnored private let manager = CLLocationManager()
    @ObservationIgnored private var onLocation: ((CLLocationCoordinate2D) -> Void)?

    override init() {
        status = Self.status(of: manager.authorizationStatus)
        super.init()
        manager.delegate = self
        manager.desiredAccuracy = kCLLocationAccuracyHundredMeters
    }

    /// Finds the rider once, asking for permission first if needed, and
    /// calls `action` with where they are. Does nothing if the rider said
    /// no (check `status` for that).
    func locate(_ action: @escaping (CLLocationCoordinate2D) -> Void) {
        switch status {
        case .allowed:
            onLocation = action
            manager.requestLocation()
        case .notAsked:
            onLocation = action
            manager.requestWhenInUseAuthorization()
        case .denied:
            break
        }
    }

    // The manager was made on the main thread, so it calls back there.

    nonisolated func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        let authorization = manager.authorizationStatus
        MainActor.assumeIsolated {
            status = Self.status(of: authorization)
            switch status {
            case .allowed where onLocation != nil: self.manager.requestLocation()
            case .denied: onLocation = nil
            default: break
            }
        }
    }

    nonisolated func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let coordinate = locations.last?.coordinate else { return }
        MainActor.assumeIsolated {
            onLocation?(coordinate)
            onLocation = nil
        }
    }

    nonisolated func locationManager(_ manager: CLLocationManager, didFailWithError error: any Error) {
        MainActor.assumeIsolated { onLocation = nil }
    }

    private static func status(of authorization: CLAuthorizationStatus) -> Status {
        switch authorization {
        case .authorizedWhenInUse, .authorizedAlways: .allowed
        case .denied, .restricted: .denied
        default: .notAsked
        }
    }
}
