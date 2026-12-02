import OBAPocketCore
import SwiftUI

/// The search field and settings button over the map.
struct SearchArea: View {
    @Bindable var map: MapModel
    var focused: FocusState<Bool>.Binding
    let openSettings: () -> Void
    @ScaledMetric(relativeTo: .body) private var buttonSize: CGFloat = 44
    @Environment(\.dynamicTypeSize) private var typeSize

    /// A field's placeholder doesn't wrap, so at the largest text sizes it's
    /// the one word.
    private var placeholder: Text {
        typeSize.isAccessibilitySize
            ? Text("Search", comment: "Placeholder in the search field over the map at very large text sizes.")
            : Text("Stop name or number", comment: "Placeholder in the search field over the map.")
    }

    /// The query, with Return (a newline in a wrapping field) closing the
    /// keyboard instead.
    private var query: Binding<String> {
        Binding {
            map.query
        } set: { [focused] text in
            if text.contains("\n") {
                map.query = text.replacing("\n", with: "")
                focused.wrappedValue = false
            } else {
                map.query = text
            }
        }
    }

    var body: some View {
        HStack(spacing: 8) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass")
                    .foregroundStyle(Color.secondaryText)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .accessibilityHidden(true)
                // Wraps at large text sizes; Return closes the keyboard.
                TextField(text: query, prompt: placeholder, axis: .vertical) {
                    Text("Find a stop by name or number", comment: "VoiceOver name for the search field over the map.")
                }
                    .lineLimit(1...3)
                    .focused(focused)
                    .submitLabel(.search)
                    .autocorrectionDisabled()
                    .accessibilityInputLabels([
                        Text("Search", comment: "Voice Control name for the stop search field."),
                        Text("Find a stop by name or number"),
                    ])
                if !map.query.isEmpty {
                    Button {
                        map.query = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundStyle(Color.secondaryText)
                            .frame(minWidth: 44, minHeight: 44)
                            .contentShape(.rect)
                    }
                    .accessibilityLabel(Text("Clear search", comment: "VoiceOver name for the button that empties the search field."))
                }
            }
            .padding(.leading, 14)
            .padding(.trailing, map.query.isEmpty ? 14 : 4)
            .frame(minHeight: 44)
            .overlayBackground(in: .capsule)
            .compositingGroup()
            .shadow(color: .black.opacity(0.2), radius: 2, y: 1)

            Button(action: openSettings) {
                Image(systemName: "gearshape")
                    .font(.title3)
                    .frame(width: min(buttonSize, 64), height: min(buttonSize, 64))
                    .overlayBackground(in: .circle)
                    .compositingGroup()
                    .shadow(color: .black.opacity(0.2), radius: 2, y: 1)
            }
            .accessibilityLabel(Text("Settings", comment: "VoiceOver name for the button that opens Settings."))
            .accessibilityIdentifier("settings")
        }
        .padding(.horizontal, 12)
        .padding(.top, 4)
        .padding(.bottom, 8)
    }
}

/// Stops matching the search, under the search field.
struct SearchResults: View {
    let map: MapModel
    let dismissKeyboard: () -> Void
    @Environment(\.locale) private var locale

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if let problem = map.searchProblem {
                Text(problem)
                    .foregroundStyle(Color.secondaryText)
                    .padding(16)
            } else if map.noResults {
                Text("No stops match “\(map.query.trimmingCharacters(in: .whitespacesAndNewlines))”.",
                     comment: "Search found nothing. The variable is what the rider typed.")
                    .foregroundStyle(Color.secondaryText)
                    .padding(16)
            }
            ForEach(Array(map.searchResults.enumerated()), id: \.element.id) { index, stop in
                if index > 0 { Divider().padding(.leading, 16) }
                Button {
                    dismissKeyboard()
                    map.choose(stop)
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(stop.name)
                            .foregroundStyle(.primary)
                        Text(resultDetail(stop))
                            .font(.footnote)
                            .foregroundStyle(Color.secondaryText)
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
        .compositingGroup()
        .shadow(color: .black.opacity(0.18), radius: 8, y: 4)
        .announces(map.searchProblem)
        .announces(map.noResults ? noResultsText : nil)
    }

    private var noResultsText: String {
        let query = map.query.trimmingCharacters(in: .whitespacesAndNewlines)
        return locale.text(Words("No stops match “\(query)”."))
    }

    /// "Southbound · Stop 431 · E Line, D Line, 21".
    private func resultDetail(_ stop: StopSummary) -> String {
        let meta = stopMeta(stop, locale: locale)
        guard !stop.routes.isEmpty else { return meta }
        let routes = stop.routes.formatted(.list(type: .and, width: .narrow).locale(locale))
        return locale.text(Words("\(meta) · \(routes)", comment: "A search result: the stop’s direction and number, then the routes that stop there."))
    }
}
