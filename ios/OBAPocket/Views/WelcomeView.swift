import SwiftUI

/// The first screen: try Seattle, or paste your agency's feeds.
struct WelcomeView: View {
    let app: AppModel
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        ScrollingScreen {
            VStack(alignment: .leading, spacing: 0) {
                AppIconTile()
                    .padding(.bottom, 20)
                Text(verbatim: "OneBusAway Pocket")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Color.accentColor)
                Text("Where’s my bus?\nStraight from the source.", comment: "Welcome screen headline, on two lines.")
                    .font(.largeTitle.bold())
                    .padding(.top, 4)
                    .accessibilityAddTraits(.isHeader)
                Text("Every stop in your city on a map, with real-time arrivals read directly from your transit agency’s public feeds. No account. No server.",
                     comment: "Welcome screen: what the app does.")
                    .font(.body)
                    .foregroundStyle(Color.secondaryText)
                    .padding(.top, 16)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24)
            .padding(.top, 48)
        } actions: {
            VStack(spacing: 12) {
                Button(action: app.trySeattle) {
                    VStack(spacing: 2) {
                        Text("Try It with Seattle", comment: "Welcome button: set up the app with Seattle’s buses.")
                            .font(.headline)
                        Text("King County Metro, set up for you", comment: "Under “Try It with Seattle”. Use the usual name for King County Metro in your language, if it has one.")
                            .font(.footnote)
                            .opacity(0.9)
                    }
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                }
                .primaryButton()
                .accessibilityIdentifier("try-seattle")

                Button(action: app.showFeedForm) {
                    Text("Use My Agency’s Feeds", comment: "Welcome button: enter another agency’s GTFS links.")
                        .frame(maxWidth: .infinity)
                }
                .secondaryButton()
                .accessibilityIdentifier("use-my-feeds")

                // Side by side, or stacked when the text is large.
                let layout = typeSize >= .xLarge
                    ? AnyLayout(VStackLayout(spacing: 0))
                    : AnyLayout(HStackLayout(spacing: 4))
                layout { alreadyHave }
                .font(.footnote)
                .multilineTextAlignment(.center)
                .padding(.top, 6)
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 16)
            .background(.background)
        }
    }

    @ViewBuilder private var alreadyHave: some View {
        Text("Already have OneBusAway where you live?", comment: "Welcome screen, before the “It does more.” link.")
            .foregroundStyle(Color.secondaryText)
            .fixedSize(horizontal: false, vertical: true)
        Button {
            app.showsWantMore = true
        } label: {
            Text("It does more.", comment: "Welcome screen link to what the full OneBusAway app adds.")
                .fontWeight(.semibold)
                .frame(minHeight: 44)
        }
        .accessibilityHint(Text("Shows what the full OneBusAway adds", comment: "VoiceOver hint for “It does more.”"))
        .accessibilityIdentifier("want-more")
    }
}
