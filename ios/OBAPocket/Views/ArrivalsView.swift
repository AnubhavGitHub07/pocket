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
                        .foregroundStyle(.secondary)
                    RouteFilter(routes: model.routes, filter: $model.filter)
                }
                .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 0))
                .listRowBackground(Color.clear)
            }

            Section {
                if model.filteredRows.isEmpty, model.hasLoaded {
                    Text(model.problem ?? MapModel.noBuses)
                        .foregroundStyle(.secondary)
                }
                ForEach(model.filteredRows) { row in
                    ArrivalRowView(row: row)
                }
            } footer: {
                VStack(alignment: .leading, spacing: 6) {
                    Text("Buses from 5 minutes ago to \(MapModel.windowMinutes) minutes from now.")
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
                .listRowInsets(EdgeInsets())
                .listRowBackground(Color.clear)
            }

            Section {
                Button(action: onWantMore) {
                    Text("Want to see where these buses are right now? \(Text("Get the full OneBusAway").foregroundStyle(Color.accentColor).fontWeight(.semibold))")
                        .foregroundStyle(.secondary)
                        .font(.subheadline)
                        .multilineTextAlignment(.leading)
                }
                .buttonStyle(.plain)
            }
        }
        .navigationTitle(model.title)
        .navigationBarTitleDisplayMode(.large)
        .refreshable { await model.refresh() }
        .task { await model.autoRefresh() }
    }
}

/// "All", then a chip per route.
private struct RouteFilter: View {
    let routes: [String]
    @Binding var filter: String?

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                chip("All", isOn: filter == nil) { filter = nil }
                ForEach(routes, id: \.self) { route in
                    chip(route, isOn: filter == route) { filter = route }
                }
            }
            .padding(.vertical, 4)
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel("Filter by route")
    }

    private func chip(_ title: String, isOn: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(title)
                .font(.subheadline.weight(.semibold))
                .padding(.horizontal, 14)
                .frame(minHeight: 36)
                .foregroundStyle(isOn ? Color.white : Color.primary)
                .background(isOn ? Color.brandFill : Color(.tertiarySystemFill), in: .capsule)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isOn ? .isSelected : [])
    }
}

/// "Save Stop" with an empty star, or "Saved" with a full one.
struct SaveLabel: View {
    let isSaved: Bool

    var body: some View {
        Label(isSaved ? "Saved" : "Save Stop", systemImage: isSaved ? "star.fill" : "star")
            .frame(maxWidth: .infinity)
    }
}

extension View {
    /// Green until saved, then light green.
    @ViewBuilder func saveButtonStyle(isSaved: Bool) -> some View {
        if isSaved {
            secondaryButton().accessibilityAddTraits(.isSelected)
        } else {
            primaryButton()
        }
    }
}
