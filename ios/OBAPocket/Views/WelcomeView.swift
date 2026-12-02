import SwiftUI

/// The first screen: try Seattle, or paste your agency's feeds.
struct WelcomeView: View {
    let app: AppModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                AppIconTile()
                    .padding(.bottom, 20)
                Text("OneBusAway Pocket")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Color.accentColor)
                Text("Where’s my bus?\nStraight from the source.")
                    .font(.largeTitle.bold())
                    .padding(.top, 4)
                    .accessibilityAddTraits(.isHeader)
                Text("Every stop in your city on a map, with real-time arrivals read directly from your transit agency’s public feeds. No account. No server.")
                    .font(.body)
                    .foregroundStyle(.secondary)
                    .padding(.top, 16)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24)
            .padding(.top, 48)
        }
        .scrollBounceBehavior(.basedOnSize)
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 12) {
                Button(action: app.trySeattle) {
                    VStack(spacing: 2) {
                        Text("Try It with Seattle")
                            .font(.headline)
                        Text("King County Metro, set up for you")
                            .font(.footnote)
                            .opacity(0.9)
                    }
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 4)
                }
                .primaryButton()

                Button(action: app.showFeedForm) {
                    Text("Use My Agency’s Feeds")
                        .frame(maxWidth: .infinity)
                }
                .secondaryButton()

                HStack(spacing: 4) {
                    Text("Already have OneBusAway where you live?")
                        .foregroundStyle(.secondary)
                    Button("It does more.") { app.showsWantMore = true }
                        .fontWeight(.semibold)
                }
                .font(.footnote)
                .multilineTextAlignment(.center)
                .padding(.top, 6)
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 16)
            .background(.background)
        }
    }
}
