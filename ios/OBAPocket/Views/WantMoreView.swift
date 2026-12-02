import SwiftUI

/// "Want more?": what a full OneBusAway adds, and where to get it.
struct WantMoreView: View {
    let isSeattle: Bool
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL

    var body: some View {
        ScrollingScreen {
            VStack(alignment: .leading, spacing: 0) {
                Text("OBA Pocket is a taste of OneBusAway", comment: "Title of the screen about the full OneBusAway app. Keep “OBA Pocket” and “OneBusAway” (app names) as is.")
                    .font(.title.bold())
                    .accessibilityAddTraits(.isHeader)
                Text("It does one thing: shows your city’s stops and when the next bus comes. A full OneBusAway for your region also gives you:",
                     comment: "“It” is OBA Pocket. A list of features follows.")
                    .foregroundStyle(Color.secondaryText)
                    .padding(.top, 8)
                    .padding(.bottom, 24)
                VStack(alignment: .leading, spacing: 14) {
                    feature("map", Text("**Live bus maps.** Where each bus is right now, and every route.", comment: "A feature of the full OneBusAway app: a bold name, then a description."))
                    feature("arrow.triangle.turn.up.right.diamond", Text("**Trip planning.** From here to there, with transfers.", comment: "A feature of the full OneBusAway app: a bold name, then a description."))
                    feature("bell", Text("**Alerts and reminders.** Detours, and a nudge before your bus.", comment: "A feature of the full OneBusAway app: a bold name, then a description."))
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24)
            .padding(.top, 40)
        } actions: {
            VStack(spacing: 8) {
                if isSeattle {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Good news: Seattle already has it.", comment: "“It” is the full OneBusAway app.")
                            .font(.subheadline.weight(.semibold))
                        Text("OneBusAway serves King County Metro and the rest of Puget Sound.", comment: "Keep “OneBusAway” as is; use the usual names for King County Metro and Puget Sound in your language, if they have them.")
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
                    Text("Get OneBusAway", comment: "Button: open the OneBusAway website. Keep “OneBusAway” as is.").frame(maxWidth: .infinity)
                }
                .primaryButton()
                Button {
                    dismiss()
                } label: {
                    Text("Keep Using OBA Pocket", comment: "Button: close this screen. Keep “OBA Pocket” as is.")
                        .frame(maxWidth: .infinity, minHeight: 44)
                }
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 12)
            .background(.background)
        }
        .presentationDragIndicator(.visible)
    }

    private func feature(_ icon: String, _ text: Text) -> some View {
        Label {
            text
        } icon: {
            Image(systemName: icon)
                .foregroundStyle(Color.accentColor)
                .accessibilityHidden(true)
        }
    }
}
