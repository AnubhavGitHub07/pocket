import OBAPocketCore
import SwiftUI

/// The panel under the map with no stop selected: the rider's saved stops.
struct MyStopsPanel: View {
    @Bindable var map: MapModel
    let located: Bool
    let expandedHeight: CGFloat
    let locate: () -> Void
    let wantMore: () -> Void

    @State private var contentHeight: CGFloat = 0
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(spacing: 0) {
            Button(action: toggleExpanded) {
                VStack(spacing: 8) {
                    Capsule()
                        .fill(Color(.systemGray3))
                        .frame(width: 36, height: 5)
                    let layout = typeSize.layout(horizontal: HStackLayout(alignment: .firstTextBaseline), stacked: VStackLayout(alignment: .leading, spacing: 2))
                    layout {
                        Text("My Stops", comment: "Title of the panel of saved stops under the map.")
                            .font(.title2.bold())
                            .foregroundStyle(.primary)
                        if !typeSize.isAccessibilitySize { Spacer() }
                        Text(map.boardStatus)
                            .font(.footnote)
                            .foregroundStyle(Color.secondaryText)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .padding(.bottom, 6)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("My Stops, \(map.boardStatus)", comment: "VoiceOver name for the My Stops panel’s header. The variable is its status, such as “Live · 8:52 PM”."))
            .accessibilityHint(map.sheetExpanded
                ? Text("Shows the map", comment: "VoiceOver hint: shrinks My Stops so the map shows.")
                : Text("Shows more of My Stops", comment: "VoiceOver hint: expands My Stops."))
            .accessibilityAddTraits(.isHeader)
            .accessibilityIdentifier("my-stops")

            ScrollView {
                content
                    .padding(.horizontal, 16)
                    .padding(.top, 4)
                    .padding(.bottom, 16)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
            }
            .frame(height: map.sheetExpanded ? expandedHeight : min(contentHeight, 260))
            .scrollBounceBehavior(.basedOnSize)
            // No blur at the edges: it fades the rows' text.
            .withoutScrollEdgeBlur()
        }
    }

    private func toggleExpanded() {
        withAnimation(reduceMotion ? nil : .snappy) { map.sheetExpanded.toggle() }
    }

    @ViewBuilder private var content: some View {
        VStack(spacing: 12) {
            if map.board.isEmpty {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Tap any stop on the map to see when its next bus comes. Save the ones you ride, and they’ll wait for you here.",
                         comment: "My Stops, before the rider saves a stop.")
                        .font(.subheadline)
                        .foregroundStyle(Color.secondaryText)
                    if !located {
                        Button(action: locate) {
                            Text("Show Stops Near Me", comment: "Button: centre the map on the rider’s location.").frame(maxWidth: .infinity)
                        }
                        .primaryButton()
                    }
                }
                .padding(16)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color(.systemBackground), in: .rect(cornerRadius: 12))
            }
            ForEach(map.board) { stop in
                BoardCard(stop: stop, rows: map.rows(for: stop)) {
                    Task { await map.open(stop.id) }
                }
            }
            if map.sheetExpanded {
                if !map.board.isEmpty {
                    Label {
                        Text("Your first stop is also a Home Screen widget.",
                             comment: "My Stops: the first saved stop can be added to the Home Screen as a widget.")
                    } icon: {
                        Image(systemName: "apps.iphone")
                            .accessibilityHidden(true)
                    }
                    .font(.footnote)
                    .foregroundStyle(Color.secondaryText)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 4)
                }
                WantMoreLink(action: wantMore) {
                    Text("Want trip planning, live bus maps and alerts? \(WantMoreLink.link)",
                         comment: "My Stops: an invitation to the full app. The variable is the link, “Get the full OneBusAway”.")
                }
                .font(.footnote)
                .padding(.horizontal, 4)
            }
        }
    }
}

/// A saved stop in My Stops, with its next buses.
private struct BoardCard: View {
    let stop: BoardStop
    let rows: [ArrivalRow]
    let open: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            Button(action: open) {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(stop.title)
                            .font(.headline)
                            .foregroundStyle(.primary)
                        Text(stop.subtitle)
                            .font(.footnote)
                            .foregroundStyle(Color.secondaryText)
                    }
                    Spacer()
                    Image(systemName: "chevron.forward")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(.tertiary)
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint(Text("Shows this stop on the map", comment: "VoiceOver hint for a saved stop in My Stops."))
            .accessibilityIdentifier("saved-stop-\(stop.id)")

            if rows.isEmpty {
                Divider()
                Text(ArrivalWindow.noBuses)
                    .font(.subheadline)
                    .foregroundStyle(Color.secondaryText)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(16)
            }
            ForEach(rows) { row in
                Divider()
                ArrivalRowView(row: row)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 2)
            }
        }
        .background(Color(.systemBackground), in: .rect(cornerRadius: 12))
    }
}

/// The panel under the map for the stop the rider tapped.
struct SelectedStopPanel: View {
    let map: MapModel
    let stop: StopSummary
    /// The most of the screen it takes; it scrolls beyond that (very large
    /// text), so the map stays in sight.
    let maxHeight: CGFloat
    let showAllArrivals: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var contentHeight: CGFloat = 0

    var body: some View {
        ScrollView {
            content
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
        }
        .frame(height: min(contentHeight, maxHeight))
        .scrollBounceBehavior(.basedOnSize)
        // No blur at the edges: it fades the rows' text.
        .withoutScrollEdgeBlur()
        .announces(map.selectionProblem)
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(stop.name)
                        .font(.title3.bold())
                        .accessibilityAddTraits(.isHeader)
                    Text(map.selectedMeta)
                        .font(.subheadline)
                        .foregroundStyle(Color.secondaryText)
                }
                Spacer()
                Button(action: map.closeSelection) {
                    Image(systemName: "xmark.circle.fill")
                        .font(.title)
                        .symbolRenderingMode(.hierarchical)
                        .foregroundStyle(Color.secondaryText)
                        .frame(minWidth: 44, minHeight: 44)
                }
                .accessibilityLabel(Text("Close", comment: "VoiceOver name for the button that closes the selected stop."))
                .accessibilityIdentifier("close-stop")
                .accessibilityHint(Text("Shows My Stops", comment: "VoiceOver hint for closing the selected stop."))
                .padding(.top, -8)
                .padding(.trailing, -8)
            }

            VStack(spacing: 0) {
                let rows = map.selectedRows ?? []
                if rows.isEmpty {
                    Group {
                        if let problem = map.selectionProblem {
                            Text(problem)
                        } else if map.selectedRows == nil {
                            Text("Finding the next buses…", comment: "The selected stop, while its arrivals load.")
                        } else {
                            Text(ArrivalWindow.noBuses)
                        }
                    }
                        .font(.subheadline)
                        .foregroundStyle(Color.secondaryText)
                        .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading)
                }
                ForEach(Array(rows.enumerated()), id: \.element.id) { index, row in
                    if index > 0 { Divider() }
                    CompactArrivalRowView(row: row)
                }
                // The last refresh failed: the rows above are from before.
                if let problem = map.selectionProblem, !rows.isEmpty {
                    Text(problem)
                        .font(.footnote)
                        .foregroundStyle(Color.secondaryText)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 4)
                }
            }

            let layout = typeSize.layout(horizontal: HStackLayout(spacing: 10), stacked: VStackLayout(spacing: 10))
            layout {
                Button {
                    map.toggleSave(stop.id)
                } label: {
                    SaveLabel(isSaved: map.isSaved(stop.id))
                }
                .saveButtonStyle(isSaved: map.isSaved(stop.id))
                .accessibilityIdentifier("save-stop")

                Button(action: showAllArrivals) {
                    Text("All Arrivals", comment: "Button: every bus coming soon to the selected stop.").frame(maxWidth: .infinity)
                }
                .secondaryButton()
                .accessibilityIdentifier("all-arrivals")
                .tint(.primary)
            }
            .padding(.top, 4)
        }
        .padding(.horizontal, 16)
        .padding(.top, 16)
        .padding(.bottom, 12)
    }
}
