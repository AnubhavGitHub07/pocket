import SwiftUI

/// "All Arrivals" for one stop, refreshed every 30 seconds while shown.
struct ArrivalsView: View {
    @Bindable var model: ArrivalsModel
    let onWantMore: () -> Void

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 12) {
                    Text(model.meta)
                        .font(.subheadline)
                        .foregroundStyle(Color.secondaryText)
                    RouteFilter(routes: model.routes, filter: $model.filter)
                }
                .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 0))
                .listRowBackground(Color.clear)
            }

            Section {
                if model.filteredRows.isEmpty, model.hasLoaded {
                    Group {
                        if let problem = model.problem {
                            Text(problem)
                        } else {
                            Text(MapModel.noBuses)
                        }
                    }
                    .foregroundStyle(Color.secondaryText)
                }
                ForEach(model.filteredRows) { row in
                    ArrivalRowView(row: row)
                }
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Buses from 5 minutes ago to \(Int(MapModel.windowMinutes)) minutes from now.",
                         comment: "All Arrivals: which buses the list covers. The variable is a number of minutes.")
                    if let note = model.realtimeNote {
                        Text(note)
                    }
                    // The last refresh failed: the rows above are from before.
                    if let problem = model.problem, !model.filteredRows.isEmpty {
                        Text(problem)
                    }
                }
            }

            Section {
                Button(action: model.toggleSave) {
                    SaveLabel(isSaved: model.isSaved)
                }
                .saveButtonStyle(isSaved: model.isSaved)
                .accessibilityIdentifier("save-stop")
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }

            Section {
                Button(action: onWantMore) {
                    Text("Want to see where these buses are right now? \(Text("Get the full OneBusAway", comment: "Link to the full OneBusAway app. Keep “OneBusAway” as is.").foregroundStyle(Color.accentColor).fontWeight(.semibold))",
                         comment: "All Arrivals: an invitation to the full app. The variable is the link, “Get the full OneBusAway”.")
                        .foregroundStyle(Color.secondaryText)
                        .font(.subheadline)
                        .multilineTextAlignment(.leading)
                }
                .buttonStyle(.plain)
                .accessibilityInputLabels([Text("Get the full OneBusAway"), Text("OneBusAway", comment: "Voice Control name for the link to the full OneBusAway app.")])
            }
        }
        .navigationTitle(model.title)
        .navigationBarTitleDisplayMode(.large)
        .refreshable { await model.refresh() }
        .task { await model.autoRefresh() }
        .announces(model.problem)
    }
}

/// "All", then a chip per route.
private struct RouteFilter: View {
    let routes: [String]
    @Binding var filter: String?

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                chip(Text("All", comment: "Route filter: show every route at the stop."),
                     spoken: Text("All routes", comment: "VoiceOver name for the route filter that shows every route."),
                     isOn: filter == nil) { filter = nil }
                    .accessibilityIdentifier("route-all")
                ForEach(routes, id: \.self) { route in
                    chip(Text(verbatim: route),
                         spoken: Text("Route \(route)", comment: "VoiceOver name for a route filter. The variable is the route’s name, such as E Line or 10."),
                         isOn: filter == route) { filter = route }
                        .accessibilityIdentifier("route-\(route)")
                }
            }
            .padding(.vertical, 4)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Filter by route", comment: "VoiceOver name for the row of route filters."))
    }

    private func chip(_ title: Text, spoken: Text, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            title
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .foregroundStyle(isOn ? Color.white : Color.primary)
                .background(isOn ? Color.brandFill : Color(.tertiarySystemFill), in: .capsule)
                .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken)
        .accessibilityInputLabels([title, spoken])
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// "Save Stop" with an empty star, or "Saved" with a full one.
struct SaveLabel: View {
    let isSaved: Bool

    var body: some View {
        Group {
            if isSaved {
                Label {
                    Text("Saved", comment: "Button: the stop is in My Stops; tap to remove it.")
                } icon: {
                    Image(systemName: "star.fill")
                }
            } else {
                Label {
                    Text("Save Stop", comment: "Button: add the stop to My Stops.")
                } icon: {
                    Image(systemName: "star")
                }
            }
        }
        .frame(maxWidth: .infinity)
    }
}

extension View {
    /// Green until saved, then light green.
    @ViewBuilder func saveButtonStyle(isSaved: Bool) -> some View {
        if isSaved {
            secondaryButton()
                .accessibilityAddTraits(.isSelected)
                .accessibilityHint(Text("Removes this stop from My Stops", comment: "VoiceOver hint for the Saved button."))
        } else {
            primaryButton()
                .accessibilityHint(Text("Adds this stop to My Stops", comment: "VoiceOver hint for the Save Stop button."))
        }
    }
}
