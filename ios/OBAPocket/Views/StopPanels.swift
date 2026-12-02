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

    var body: some View {
        VStack(spacing: 0) {
            Button {
                withAnimation(.snappy) { map.sheetExpanded.toggle() }
            } label: {
                VStack(spacing: 8) {
                    Capsule()
                        .fill(Color(.systemGray3))
                        .frame(width: 36, height: 5)
                    HStack(alignment: .firstTextBaseline) {
                        Text("My Stops")
                            .font(.title2.bold())
                            .foregroundStyle(.primary)
                        Spacer()
                        Text(map.boardStatus)
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .padding(.bottom, 6)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("My Stops, \(map.boardStatus)")
            .accessibilityHint(map.sheetExpanded ? "Shows the map" : "Shows more of My Stops")

            ScrollView {
                content
                    .padding(.horizontal, 16)
                    .padding(.top, 4)
                    .padding(.bottom, 16)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { contentHeight = $0 }
            }
            .frame(height: map.sheetExpanded ? expandedHeight : min(contentHeight, 260))
            .scrollBounceBehavior(.basedOnSize)
        }
    }

    @ViewBuilder private var content: some View {
        VStack(spacing: 12) {
            if map.board.isEmpty {
                VStack(alignment: .leading, spacing: 12) {
                    Text("Tap any stop on the map to see when its next bus comes. Save the ones you ride, and they’ll wait for you here.")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    if !located {
                        Button(action: locate) {
                            Text("Show Stops Near Me").frame(maxWidth: .infinity)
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
                Button(action: wantMore) {
                    Text("Want trip planning, live bus maps and alerts? \(Text("Get the full OneBusAway").foregroundStyle(Color.accentColor).fontWeight(.semibold))")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                        .multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .buttonStyle(.plain)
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
                            .foregroundStyle(.secondary)
                    }
                    Spacer()
                    Image(systemName: "chevron.right")
                        .font(.footnote.weight(.semibold))
                        .foregroundStyle(.tertiary)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 10)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityHint("Shows this stop on the map")

            if rows.isEmpty {
                Divider()
                Text(MapModel.noBuses)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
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
    let showAllArrivals: () -> Void
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .top) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(stop.name)
                        .font(.title3.bold())
                        .accessibilityAddTraits(.isHeader)
                    Text(map.selectedMeta)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                Button(action: map.closeSelection) {
                    Image(systemName: "xmark.circle.fill")
                        .font(.system(size: 28))
                        .symbolRenderingMode(.hierarchical)
                        .foregroundStyle(.secondary)
                        .frame(width: 44, height: 44)
                }
                .accessibilityLabel("Close")
                .padding(.top, -8)
                .padding(.trailing, -8)
            }

            VStack(spacing: 0) {
                let rows = map.selectedRows ?? []
                if rows.isEmpty {
                    Text(map.selectionProblem ?? (map.selectedRows == nil ? "Finding the next buses…" : MapModel.noBuses))
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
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
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(.top, 4)
                }
            }

            // Side by side, or stacked when the text is very large.
            let layout = typeSize.isAccessibilitySize
                ? AnyLayout(VStackLayout(spacing: 10))
                : AnyLayout(HStackLayout(spacing: 10))
            layout {
                Button {
                    map.toggleSave(stop.id)
                } label: {
                    SaveLabel(isSaved: map.isSaved(stop.id))
                }
                .saveButtonStyle(isSaved: map.isSaved(stop.id))

                Button(action: showAllArrivals) {
                    Text("All Arrivals").frame(maxWidth: .infinity)
                }
                .secondaryButton()
                .tint(.primary)
            }
            .padding(.top, 4)
        }
        .padding(.horizontal, 16)
        .padding(.top, 16)
        .padding(.bottom, 12)
    }
}
