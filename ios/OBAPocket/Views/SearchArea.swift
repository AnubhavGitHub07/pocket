import OBAPocketCore
import SwiftUI

/// The search field and settings button over the map, and search results.
struct SearchArea: View {
    @Bindable var map: MapModel
    let openSettings: () -> Void
    @FocusState private var focused: Bool

    var body: some View {
        VStack(spacing: 8) {
            HStack(spacing: 8) {
                HStack(spacing: 8) {
                    Image(systemName: "magnifyingglass")
                        .foregroundStyle(.secondary)
                        .accessibilityHidden(true)
                    TextField("Stop name or number", text: $map.query)
                        .focused($focused)
                        .submitLabel(.search)
                        .autocorrectionDisabled()
                        .accessibilityLabel("Find a stop by name or number")
                    if !map.query.isEmpty {
                        Button {
                            map.query = ""
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(.secondary)
                        }
                        .accessibilityLabel("Clear search")
                    }
                }
                .padding(.horizontal, 14)
                .frame(minHeight: 44)
                .background(.regularMaterial, in: .capsule)
                .shadow(color: .black.opacity(0.2), radius: 2, y: 1)

                Button(action: openSettings) {
                    Image(systemName: "gearshape")
                        .font(.system(size: 20))
                        .frame(width: 44, height: 44)
                        .background(.regularMaterial, in: .circle)
                        .shadow(color: .black.opacity(0.2), radius: 2, y: 1)
                }
                .accessibilityLabel("Settings")
            }

            if map.isSearching {
                SearchResults(map: map) { focused = false }
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 4)
    }
}

private struct SearchResults: View {
    let map: MapModel
    let dismissKeyboard: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if map.noResults {
                Text("No stops match “\(map.query.trimmingCharacters(in: .whitespaces))”.")
                    .foregroundStyle(.secondary)
                    .padding(16)
            }
            ForEach(Array(map.searchResults.prefix(8).enumerated()), id: \.element.id) { index, stop in
                if index > 0 { Divider().padding(.leading, 16) }
                Button {
                    dismissKeyboard()
                    map.choose(stop)
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(stop.name)
                            .foregroundStyle(.primary)
                        Text(([stopMeta(stop)] + [stop.routes.joined(separator: ", ")].filter { !$0.isEmpty }).joined(separator: " · "))
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 6)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(.systemBackground), in: .rect(cornerRadius: 14))
        .shadow(color: .black.opacity(0.18), radius: 8, y: 4)
    }
}
