import MapKit
import OBAPocketCore
import SwiftUI

/// The home screen: the stop map, with search on top and My Stops (or the
/// selected stop) below.
struct MapScreen: View {
    @Bindable var app: AppModel
    @Bindable var map: MapModel

    @State private var position: MapCameraPosition = .automatic
    @State private var path: [StopSummary] = []
    /// Made once, on appear: a `@State` default would build a new location
    /// manager every time this view is re-created.
    @State private var location: LocationPermission?
    @State private var located = false
    @State private var showsLocationOff = false
    @State private var screenHeight: CGFloat = 800
    @FocusState private var searchFocused: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        NavigationStack(path: $path) {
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
                    // Searching: the results need the room.
                    if !searchFocused, !map.isSearching {
                        bottom
                    }
                }
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { screenHeight = $0 }
                .navigationTitle(Text("Map", comment: "The map screen’s title (read by VoiceOver; the bar is hidden)."))
                .toolbar(.hidden, for: .navigationBar)
                .navigationDestination(for: StopSummary.self) { stop in
                    ArrivalsScreen(app: app, stop: stop)
                }
        }
        .onAppear {
            if location == nil { location = LocationPermission() }
        }
        // Only while the map shows: All Arrivals refreshes itself.
        .task(id: path.isEmpty) {
            if path.isEmpty { await map.autoRefresh() }
        }
        .onChange(of: map.initialRegion, initial: true) { _, region in
            guard let region, position == .automatic else { return }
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
        .onChange(of: path) { _, path in
            // Back from All Arrivals: the rider may have saved the stop, and
            // the selected stop's times are as old as when they left.
            if path.isEmpty { Task { await map.refresh() } }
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
    }

    private var bottom: some View {
        VStack(spacing: 10) {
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

            Group {
                if let selected = map.selected {
                    SelectedStopPanel(map: map, stop: selected, maxHeight: screenHeight * 0.6) {
                        path.append(selected)
                    }
                } else {
                    MyStopsPanel(
                        map: map,
                        located: located,
                        expandedHeight: screenHeight * 0.72,
                        locate: locate,
                        wantMore: { app.showsWantMore = true }
                    )
                }
            }
            .background(
                Color(.secondarySystemBackground),
                in: UnevenRoundedRectangle(topLeadingRadius: 14, topTrailingRadius: 14)
            )
            .background(ignoresSafeAreaEdges: .bottom)
            // One shadow for the shape, not one behind each piece of text.
            .compositingGroup()
            .shadow(color: .black.opacity(0.15), radius: 8, y: -2)
        }
    }

    /// Centres on the rider, asking for location the first time.
    private func locate() {
        guard let location else { return }
        if location.status == .denied {
            showsLocationOff = true
            return
        }
        location.locate { coordinate in
            located = true
            withAnimation(reduceMotion ? nil : .default) {
                position = .region(MKCoordinateRegion(center: coordinate, latitudinalMeters: 800, longitudinalMeters: 800))
            }
        }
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
            map.viewportChanged(Bounds(
                minLat: region.center.latitude - region.span.latitudeDelta / 2,
                maxLat: region.center.latitude + region.span.latitudeDelta / 2,
                minLon: region.center.longitude - region.span.longitudeDelta / 2,
                maxLon: region.center.longitude + region.span.longitudeDelta / 2
            ))
        }
    }

    private var pinItems: [PinItem] {
        map.pins.map { stop in
            PinItem(stop: stop, isSaved: map.isSaved(stop.id), isSelected: map.selected?.id == stop.id)
        }
    }
}

/// All Arrivals, keeping its model while shown.
private struct ArrivalsScreen: View {
    let app: AppModel
    @State private var model: ArrivalsModel

    init(app: AppModel, stop: StopSummary) {
        self.app = app
        model = app.arrivalsModel(for: stop)
    }

    var body: some View {
        ArrivalsView(model: model) { app.showsWantMore = true }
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
                .overlayBackground(in: .circle)
                .compositingGroup()
                .shadow(color: .black.opacity(0.2), radius: 2, y: 1)
        }
        .accessibilityLabel(Text("Show my location", comment: "VoiceOver name for the button that centres the map on the rider."))
        .accessibilityInputLabels([
            Text("Show my location"),
            Text("My location", comment: "Voice Control name for the button that centres the map on the rider."),
            Text("Locate", comment: "Voice Control name for the button that centres the map on the rider."),
        ])
    }
}
