import SwiftUI

/// "Want more?": what a full OneBusAway adds, and where to get it.
struct WantMoreView: View {
    let isSeattle: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text("OBA Pocket is a taste of OneBusAway")
                    .font(.title.bold())
                    .accessibilityAddTraits(.isHeader)
                Text("It does one thing: shows your city’s stops and when the next bus comes. A full OneBusAway for your region also gives you:")
                    .foregroundStyle(.secondary)
                    .padding(.top, 8)
                    .padding(.bottom, 24)
                VStack(alignment: .leading, spacing: 14) {
                    feature("map", "Live bus maps.", "Where each bus is right now, and every route.")
                    feature("arrow.triangle.turn.up.right.diamond", "Trip planning.", "From here to there, with transfers.")
                    feature("bell", "Alerts and reminders.", "Detours, and a nudge before your bus.")
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24)
            .padding(.top, 40)
        }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 8) {
                if isSeattle {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Good news: Seattle already has it.")
                            .font(.subheadline.weight(.semibold))
                        Text("OneBusAway serves King County Metro and the rest of Puget Sound.")
                            .font(.subheadline)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 16)
                    .padding(.vertical, 14)
                    .background(Color.accentColor.opacity(0.12), in: .rect(cornerRadius: 14))
                    .padding(.bottom, 8)
                }
                Button {
                    if let url = URL(string: "https://onebusaway.org") { openURL(url) }
                } label: {
                    Text("Get OneBusAway").frame(maxWidth: .infinity)
                }
                .primaryButton()
                Button("Keep Using OBA Pocket") { dismiss() }
                    .frame(minHeight: 44)
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 12)
            .background(.background)
        }
        .presentationDragIndicator(.visible)
    }

    private func feature(_ icon: String, _ title: String, _ detail: String) -> some View {
        Label {
            Text("\(Text(title).bold()) \(detail)")
        } icon: {
            Image(systemName: icon)
                .foregroundStyle(Color.accentColor)
        }
    }
}
