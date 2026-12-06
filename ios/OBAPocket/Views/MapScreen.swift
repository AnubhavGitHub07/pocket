import FloatingPanel
import MapKit
import OBAPocketCore
import SwiftUI

/// The home screen: the stop map, with search on top and My Stops (or the
/// selected stop) below.
struct MapScreen: View {
    @Bindable var app: AppModel
    @Bindable var map: MapModel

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
        // Here, not on the stop's panel: the panel is hidden while
        // searching, and a problem found then must still be said.
        .announces(map.selectionAnnouncement)
        .task { await map.autoRefresh() }
        .task { await map.followSavedStops() }
        .onChange(of: reduceMotion, initial: true) { _, reduce in map.reduceMotion = reduce }
        // On launch and each time the rider comes back: a week-old schedule
        // updates by itself. Not canceled with the view: it's Update Now.
        .onChange(of: scenePhase, initial: true) { _, phase in
            guard phase == .active else { return }
            Task { await app.updateScheduleIfOld() }
        }
        // Back in the app: the times at once, not at the next half minute.
        .onChange(of: scenePhase) { _, phase in
            guard phase == .active else { return }
            Task { await map.refresh() }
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
        StopMap(map: map)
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
            SelectedStopPanel(map: map, stop: selected.stop, proxy: proxy, headerHeight: $panelHeaderHeight, openSettings: app.openSettings) {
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
            map.centre(on: coordinate)
        }, failed: {
            // The map stays where it is.
            showsLocationFailed = true
        })
    }
}

/// The map and its stop pins, in a view of its own so search typing and
/// panel changes don't rebuild the pins.
private struct StopMap: View {
    @Bindable var map: MapModel
    /// Where the Stops rotor finds each pin, which MapKit hosts apart.
    @Namespace private var pinRotor

    var body: some View {
        Map(position: $map.position) {
            UserAnnotation()
            // Each pin reads whether it's saved or selected itself: its
            // identity is the stop alone, so MapKit keeps its annotation.
            ForEach(map.pins) { pin in
                let stop = pin.stop
                Annotation(stop.name, coordinate: CLLocationCoordinate2D(latitude: stop.lat, longitude: stop.lon), anchor: .center) {
                    StopPin(pin: pin, map: map)
                        .accessibilityRotorEntry(id: stop.id, in: pinRotor)
                }
                .annotationTitles(.hidden)
            }
        }
        .mapStyle(.standard(pointsOfInterest: .excludingAll))
        // VoiceOver: the Stops rotor goes down the map through the stops in
        // view (MapKit has no view for a pin out of sight).
        .accessibilityRotor(Words("Stops", comment: "VoiceOver rotor on the map: jumps to each stop on it.")) {
            ForEach(map.stopsInReadingOrder) { listing in
                AccessibilityRotorEntry(Text(verbatim: listing.stop.name), id: listing.id, in: pinRotor)
            }
        }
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
}

/// A stop on the map: outlined, or filled green when saved or selected.
private struct StopPin: View {
    let pin: StopListing
    let map: MapModel

    private var stop: StopSummary { pin.stop }
    private var isSaved: Bool { map.isSaved(stop.id) }
    private var isSelected: Bool { map.selected?.id == stop.id }

    var body: some View {
        let size: CGFloat = isSelected ? 40 : 28
        let filled = isSaved || isSelected
        Button { map.select(stop) } label: {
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
        .accessibilityInputLabels([Text(verbatim: stop.name), Text(verbatim: pin.number)])
        .accessibilityAddTraits(isSelected ? .isSelected : [])
        .accessibilityIdentifier("stop-\(stop.id)")
    }

    /// "Southbound · Stop 431, saved".
    private var accessibilityValue: Text {
        let meta = pin.meta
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

