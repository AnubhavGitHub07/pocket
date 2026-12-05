import FloatingPanel
import MapKit
import OBAPocketCore
import SwiftUI

/// The home screen: the stop map, with search on top and My Stops (or the
/// selected stop) below.
struct MapScreen: View {
    @Bindable var app: AppModel
    @Bindable var map: MapModel

    @State private var position: MapCameraPosition = .automatic
    /// Made once, on appear: a `@State` default would build a new location
    /// manager every time this view is re-created.
    @State private var location: LocationPermission?
    @State private var located = false
    @State private var showsLocationOff = false
    @State private var showsLocationRestricted = false
    @State private var showsLocationFailed = false
    /// The screen's height between the safe areas, the panel's, and its
    /// header's (its smallest size).
    @State private var screenHeight: CGFloat = 800
    @State private var panelHeight: CGFloat = 0
    @State private var panelHeaderHeight: CGFloat = 80
    @State private var panelLayout = MapPanelLayout(tipHeight: 80)
    @FocusState private var searchFocused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.scenePhase) private var scenePhase

    /// The panel shows over the map, but not while searching: the results
    /// need the room.
    private var showsPanel: Bool {
        !searchFocused && !map.isSearching
    }

    var body: some View {
        NavigationStack {
            mapWithPanel
                .navigationTitle(Text("Map", comment: "The map screen’s title (read by VoiceOver; the bar is hidden)."))
                .toolbar(.hidden, for: .navigationBar)
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { screenHeight = $0 }
        .onAppear {
            if location == nil { location = LocationPermission() }
        }
        .task { await map.autoRefresh() }
        // On launch and each time the rider comes back: a week-old schedule
        // updates by itself. Not canceled with the view: it's Update Now.
        .onChange(of: scenePhase, initial: true) { _, phase in
            guard phase == .active else { return }
            Task { await app.updateScheduleIfOld() }
        }
        .onChange(of: map.initialRegion, initial: true) { _, region in
            guard let region, position == .automatic else { return }
            if let place = map.initialPlace {
                position = .camera(MapCamera(
                    centerCoordinate: CLLocationCoordinate2D(latitude: place.lat, longitude: place.lon),
                    distance: place.distance,
                    heading: place.heading
                ))
                return
            }
            position = .region(MKCoordinateRegion(
                center: CLLocationCoordinate2D(latitude: region.centerLat, longitude: region.centerLon),
                span: MKCoordinateSpan(latitudeDelta: region.latSpan, longitudeDelta: region.lonSpan)
            ))
        }
        .onChange(of: map.focus) { _, focus in
            guard let focus else { return }
            withAnimation(reduceMotion ? nil : .default) {
                position = .region(MKCoordinateRegion(
                    center: CLLocationCoordinate2D(latitude: focus.latitude, longitude: focus.longitude),
                    latitudinalMeters: 500, longitudinalMeters: 500
                ))
            }
        }
        .sheet(item: $app.settings) { settings in
            SettingsView(app: app, settings: settings)
        }
        .alert(Text("Location is off for OBA Pocket", comment: "Alert title. Keep “OBA Pocket” (the app’s name) as is."), isPresented: $showsLocationOff) {
            Button {
                if let url = URL(string: UIApplication.openSettingsURLString) {
                    UIApplication.shared.open(url)
                }
            } label: {
                Text("Open Settings", comment: "Alert button: open the iPhone’s Settings app.")
            }
            Button(role: .cancel) {} label: {
                Text("Not Now", comment: "Alert button: dismiss.")
            }
        } message: {
            Text("To see the stops near you, allow location in Settings.", comment: "Alert message. “Settings” is the iPhone’s Settings app.")
        }
        .alert(Text("Couldn’t find where you are", comment: "Alert title: the iPhone didn’t return a location when the rider asked to see stops near them."), isPresented: $showsLocationFailed) {
            Button(role: .cancel) {} label: {
                Text("OK", comment: "Alert button: dismiss.")
            }
        } message: {
            Text("Find stops by moving the map or searching instead.", comment: "Alert message when the rider’s location can’t be used to find stops.")
        }
        // Screen Time or a managed iPhone: Settings can't turn it on.
        .alert(Text("Location isn’t available on this iPhone", comment: "Alert title: Screen Time or the iPhone’s manager has turned location off, so the rider can’t allow it."), isPresented: $showsLocationRestricted) {
            Button(role: .cancel) {} label: {
                Text("OK", comment: "Alert button: dismiss.")
            }
        } message: {
            Text("Find stops by moving the map or searching instead.", comment: "Alert message when the rider’s location can’t be used to find stops.")
        }
    }

    /// The map, its search bar and controls, and the panel over it.
    private var mapWithPanel: some View {
        searchableMap
            .floatingPanel { proxy in
                panel(proxy)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { panelHeight = $0 }
            }
            .floatingPanelLayout(panelLayout)
            .floatingPanelState(panelState)
            // The content resizes with the panel, so its rows scroll into
            // the part that shows.
            .floatingPanelContentMode(.fitToBounds)
            .floatingPanelSurfaceAppearance(Self.panelSurface)
            .floatingPanelGrabberHandlePadding(6)
            .onChange(of: panelHeaderHeight) { _, height in
                // The smallest size, just the header: a new layout only when
                // it changes (each one lays the panel out again).
                let tip = height.rounded()
                if tip != panelLayout.tipHeight { panelLayout = MapPanelLayout(tipHeight: tip) }
            }
    }

    /// Clear, for the glass inside it; rounded at the top.
    private static let panelSurface: SurfaceAppearance = {
        let shadow = SurfaceAppearance.Shadow()
        shadow.opacity = 0.15
        shadow.radius = 8
        shadow.offset = CGSize(width: 0, height: -2)
        return .transparent(cornerRadius: 28, shadows: [shadow])
    }()

    private var searchableMap: some View {
        StopMap(map: map, position: $position)
            .overlay(alignment: .top) {
                if map.isSearching {
                    SearchResults(map: map) { searchFocused = false }
                        .padding(.horizontal, 12)
                }
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                SearchArea(map: map, focused: $searchFocused, openSettings: app.openSettings)
            }
            .safeAreaInset(edge: .bottom, spacing: 0) {
                if showsPanel {
                    // Above the panel, as far up as it goes part way.
                    controls
                        .padding(.bottom, min(panelHeight, screenHeight * 0.6) + 8)
                }
            }
    }

    @ViewBuilder private func panel(_ proxy: FloatingPanelProxy) -> some View {
        if let selected = map.selected {
            SelectedStopPanel(map: map, stop: selected, proxy: proxy, headerHeight: $panelHeaderHeight, openSettings: app.openSettings) {
                app.showsWantMore = true
            }
        } else {
            MyStopsPanel(
                map: map,
                // Restricted: Show Stops Near Me can never work, so it isn't offered.
                located: located || location?.status == .restricted,
                proxy: proxy,
                headerHeight: $panelHeaderHeight,
                locate: locate,
                openSettings: app.openSettings,
                wantMore: { app.showsWantMore = true }
            )
        }
    }

    /// The model's detent, or hidden while searching.
    private var panelState: Binding<FloatingPanelState?> {
        Binding {
            showsPanel ? map.sheetDetent.panelState : .hidden
        } set: { state in
            if let state, let detent = SheetDetent(state) { map.sheetDetent = detent }
        }
    }

    private var controls: some View {
        HStack(alignment: .bottom) {
            if map.showsZoomHint {
                Text("Zoom in to see more stops", comment: "Over the map, when there are too many stops to show.")
                    .font(.footnote.weight(.semibold))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 8)
                    .overlayBackground(in: .capsule)
            }
            Spacer()
            LocateButton(action: locate)
        }
        .padding(.horizontal, 12)
    }

    /// Centres on the rider, asking for location the first time.
    private func locate() {
        guard let location else { return }
        switch location.status {
        case .denied:
            showsLocationOff = true
            return
        case .restricted:
            showsLocationRestricted = true
            return
        case .notAsked, .allowed:
            break
        }
        location.locate(found: { coordinate in
            located = true
            withAnimation(reduceMotion ? nil : .default) {
                position = .region(MKCoordinateRegion(center: coordinate, latitudinalMeters: 800, longitudinalMeters: 800))
            }
        }, failed: {
            // The map stays where it is.
            showsLocationFailed = true
        })
    }
}

/// The map and its stop pins, in a view of its own so search typing and
/// panel changes don't rebuild the pins.
private struct StopMap: View {
    let map: MapModel
    @Binding var position: MapCameraPosition

    var body: some View {
        Map(position: $position) {
            UserAnnotation()
            // MapKit keeps an annotation's view while its identity holds, so
            // the pin's look is part of its identity.
            ForEach(pinItems) { pin in
                Annotation(pin.stop.name, coordinate: CLLocationCoordinate2D(latitude: pin.stop.lat, longitude: pin.stop.lon), anchor: .center) {
                    StopPin(stop: pin.stop, isSaved: pin.isSaved, isSelected: pin.isSelected) {
                        map.select(pin.stop)
                    }
                }
                .annotationTitles(.hidden)
            }
        }
        .mapStyle(.standard(pointsOfInterest: .excludingAll))
        // The keyboard covers the map rather than shrinking it.
        .ignoresSafeArea(.keyboard)
        .mapControls {
            MapCompass()
            MapScaleView()
        }
        .onMapCameraChange(frequency: .onEnd) { context in
            let region = context.region
            let camera = context.camera
            map.viewportChanged(Bounds(
                minLat: region.center.latitude - region.span.latitudeDelta / 2,
                maxLat: region.center.latitude + region.span.latitudeDelta / 2,
                minLon: region.center.longitude - region.span.longitudeDelta / 2,
                maxLon: region.center.longitude + region.span.longitudeDelta / 2
            ), camera: MapPlace(
                lat: camera.centerCoordinate.latitude, lon: camera.centerCoordinate.longitude,
                distance: camera.distance, heading: camera.heading
            ))
        }
    }

    private var pinItems: [PinItem] {
        map.pins.map { stop in
            PinItem(stop: stop, isSaved: map.isSaved(stop.id), isSelected: map.selected?.id == stop.id)
        }
    }
}

private struct PinItem: Identifiable {
    let stop: StopSummary
    let isSaved: Bool
    let isSelected: Bool

    var id: String { "\(stop.id)|\(isSaved)|\(isSelected)" }
}

/// A stop on the map: outlined, or filled green when saved or selected.
private struct StopPin: View {
    let stop: StopSummary
    let isSaved: Bool
    let isSelected: Bool
    let action: () -> Void
    @Environment(\.locale) private var locale

    var body: some View {
        let size: CGFloat = isSelected ? 40 : 28
        let filled = isSaved || isSelected
        Button(action: action) {
            BusGlyph()
                .stroke(filled ? Color.white : Color.brandFill, style: StrokeStyle(lineWidth: isSelected ? 2.2 : 1.8, lineCap: .round, lineJoin: .round))
                .frame(width: size * 0.5, height: size * 0.5)
                .frame(width: size, height: size)
                .background(filled ? Color.brandFill : Color.white, in: .circle)
                .overlay {
                    Circle().strokeBorder(isSelected ? Color.white : Color.brandFill, lineWidth: isSelected ? 3 : 2)
                }
                .compositingGroup()
                .shadow(color: .black.opacity(0.3), radius: 1.5, y: 1)
                .frame(width: 44, height: 44)
                .contentShape(.circle)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: stop.name))
        .accessibilityValue(accessibilityValue)
        .accessibilityHint(Text("Shows this stop’s next buses", comment: "VoiceOver hint for a stop on the map."))
        .accessibilityInputLabels([Text(verbatim: stop.name), Text(stopNumber(stop.code ?? stop.id, locale: locale))])
        .accessibilityAddTraits(isSelected ? .isSelected : [])
        .accessibilityIdentifier("stop-\(stop.id)")
    }

    /// "Southbound · Stop 431, saved".
    private var accessibilityValue: Text {
        let meta = stopMeta(stop, locale: locale)
        return isSaved
            ? Text("\(meta), saved", comment: "VoiceOver, for a saved stop on the map. The variable is the stop’s direction and number (“Southbound · Stop 431”).")
            : Text(verbatim: meta)
    }
}

private struct LocateButton: View {
    let action: () -> Void
    @ScaledMetric(relativeTo: .body) private var size: CGFloat = 44

    var body: some View {
        Button(action: action) {
            Image(systemName: "location.fill")
                .font(.body)
                .foregroundStyle(.blue)
                .frame(width: min(size, 64), height: min(size, 64))
                .floatingControl(in: .circle)
        }
        .accessibilityLabel(Text("Show my location", comment: "VoiceOver name for the button that centres the map on the rider."))
        .accessibilityInputLabels([
            Text("Show my location"),
            Text("My location", comment: "Voice Control name for the button that centres the map on the rider."),
            Text("Locate", comment: "Voice Control name for the button that centres the map on the rider."),
        ])
    }
}

