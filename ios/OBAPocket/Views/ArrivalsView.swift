import SwiftUI

/// "All Arrivals" for one stop, refreshed every 30 seconds while shown.
struct ArrivalsView: View {
    @Bindable var model: ArrivalsModel
    let onWantMore: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // A plain stack rather than a List, so every row stays laid out:
        // the accessibility audit can't measure rows a List has recycled
        // after larger text pushed them off screen.
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 12) {
                    // A large title would cut the stop's name short.
                    if typeSize.isAccessibilitySize {
                        Text(model.title)
                            .font(.title.bold())
                            .accessibilityAddTraits(.isHeader)
                    }
                    Text(model.meta)
                        .font(.subheadline)
                        .foregroundStyle(Color.secondaryText)
                    RouteFilter(routes: model.routes, filter: $model.filter)
                }
                .padding(.horizontal, 4)

                VStack(spacing: 0) {
                    if model.filteredRows.isEmpty, model.hasLoaded {
                        Group {
                            if let problem = model.problem {
                                Text(problem)
                            } else {
                                Text(ArrivalWindow.noBuses)
                            }
                        }
                        .foregroundStyle(Color.secondaryText)
                        .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    }
                    ForEach(Array(model.filteredRows.enumerated()), id: \.element.id) { index, row in
                        if index > 0 { Divider() }
                        ArrivalRowView(row: row)
                            .padding(.vertical, 6)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 6)
                .background(Color(.secondarySystemGroupedBackground), in: .rect(cornerRadius: 20))

                VStack(alignment: .leading, spacing: 6) {
                    Text("Buses from 5 minutes ago to \(Int(ArrivalWindow.minutes)) minutes from now.",
                         comment: "All Arrivals: which buses the list covers. The variable is a number of minutes.")
                    if let note = model.realtimeNote {
                        Text(note)
                    }
                    // The last refresh failed: the rows above are from before.
                    if let problem = model.problem, !model.filteredRows.isEmpty {
                        Text(problem)
                    }
                }
                .font(.footnote)
                .foregroundStyle(Color.secondaryText)
                .padding(.horizontal, 4)

                Button(action: model.toggleSave) {
                    SaveLabel(isSaved: model.isSaved)
                }
                .saveButtonStyle(isSaved: model.isSaved)
                .accessibilityIdentifier("save-stop")

                WantMoreLink(action: onWantMore) {
                    Text("Want to see where these buses are right now? \(WantMoreLink.link)",
                         comment: "All Arrivals: an invitation to the full app. The variable is the link, “Get the full OneBusAway”.")
                }
                .font(.subheadline)
                .padding(.horizontal, 4)
            }
            .padding(.horizontal, 16)
            .padding(.bottom, 16)
        }
        .background(Color(.systemGroupedBackground))
        .navigationTitle(model.title)
        .navigationBarTitleDisplayMode(typeSize.isAccessibilitySize ? .inline : .large)
        .refreshable { await model.refresh() }
        .task { await model.autoRefresh() }
        .announces(model.problem)
    }
}

/// A sentence ending in "Get the full OneBusAway", which opens Want More.
struct WantMoreLink: View {
    let action: () -> Void
    @ViewBuilder let text: () -> Text

    /// The link itself, for the sentence to end with.
    static var link: Text {
        Text("Get the full OneBusAway", comment: "Link to the full OneBusAway app. Keep “OneBusAway” as is.")
            .foregroundStyle(Color.accentColor)
            .fontWeight(.semibold)
    }

    var body: some View {
        Button(action: action) {
            text()
                .foregroundStyle(Color.secondaryText)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.plain)
        .accessibilityInputLabels([
            Text("Get the full OneBusAway"),
            Text("OneBusAway", comment: "Voice Control name for the link to the full OneBusAway app."),
        ])
    }
}

/// "All", then a chip per route.
private struct RouteFilter: View {
    let routes: [String]
    @Binding var filter: String?
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        // One scrolling row, or, when the text is very large (and chips
        // would run off the edge), wrapped onto as many lines as it takes.
        Group {
            if typeSize.isAccessibilitySize {
                WrappingLayout(spacing: 8) { chips }
            } else {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) { chips }
                }
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text("Filter by route", comment: "VoiceOver name for the row of route filters."))
    }

    @ViewBuilder private var chips: some View {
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
                        // Green on the light green fill is short of 4.5:1.
                        .foregroundStyle(Color.primary)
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

/// Lays its views out left to right (or right to left), starting a new line
/// when the next one won't fit.
private struct WrappingLayout: Layout {
    var spacing: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let rows = rows(width: proposal.width ?? .infinity, subviews: subviews)
        let width = rows.map { $0.width }.max() ?? 0
        let height = rows.map(\.height).reduce(0, +) + spacing * CGFloat(max(rows.count - 1, 0))
        return CGSize(width: width, height: height)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        var y = bounds.minY
        for row in rows(width: bounds.width, subviews: subviews) {
            var x = bounds.minX
            for (index, size) in zip(row.indices, row.sizes) {
                // A chip wider than the screen wraps its own text.
                subviews[index].place(at: CGPoint(x: x, y: y), proposal: ProposedViewSize(width: min(size.width, bounds.width), height: nil))
                x += size.width + spacing
            }
            y += row.height + spacing
        }
    }

    private struct Row {
        var indices: [Int] = []
        var sizes: [CGSize] = []
        var width: CGFloat = 0
        var height: CGFloat = 0
    }

    private func rows(width: CGFloat, subviews: Subviews) -> [Row] {
        var rows = [Row()]
        for index in subviews.indices {
            // A chip wider than the line is measured at the line's width,
            // so the taller, wrapped chip isn't overlapped by the next row.
            var size = subviews[index].sizeThatFits(.unspecified)
            if size.width > width {
                size = subviews[index].sizeThatFits(ProposedViewSize(width: width, height: nil))
            }
            if !rows[rows.count - 1].indices.isEmpty, rows[rows.count - 1].width + spacing + size.width > width {
                rows.append(Row())
            }
            var row = rows[rows.count - 1]
            row.width += (row.indices.isEmpty ? 0 : spacing) + size.width
            row.height = max(row.height, size.height)
            row.indices.append(index)
            row.sizes.append(size)
            rows[rows.count - 1] = row
        }
        return rows
    }
}
