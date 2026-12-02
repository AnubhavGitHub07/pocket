import SwiftUI

/// "Your Agency's Feeds": paste the agency's GTFS links.
struct FeedFormView: View {
    @Bindable var app: AppModel

    private var errors: [FeedForm.Field: String] {
        app.showsFeedErrors ? app.feedForm.errors : [:]
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Paste the links from your agency’s developer page. Search “GTFS” with your agency’s name, or look it up on Transitland or the Mobility Database.")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .listRowBackground(Color.clear)
                        .listRowInsets(EdgeInsets(top: 0, leading: 20, bottom: 0, trailing: 20))
                }
                Section("Schedule (required)") {
                    LinkField("Static GTFS (.zip)", text: $app.feedForm.staticURL, prompt: "https://…/gtfs.zip", error: errors[.staticURL])
                }
                Section {
                    LinkField("Trip Updates", text: $app.feedForm.tripUpdatesURL, prompt: "https://…/tripupdates.pb", error: errors[.tripUpdatesURL])
                    LinkField("Vehicle Positions (optional)", text: $app.feedForm.vehiclePositionsURL, prompt: "https://…/vehiclepositions.pb", error: errors[.vehiclePositionsURL])
                } header: {
                    Text("Real-time (recommended)")
                } footer: {
                    Text("Without real-time, OBA Pocket shows scheduled times only.")
                }
                Section {
                    LinkField("Key name", text: $app.feedForm.headerName, prompt: "x-api-key", error: errors[.headerName], isURL: false)
                    LinkField("Key", text: $app.feedForm.headerValue, prompt: "Your key", error: errors[.headerValue], isURL: false)
                } header: {
                    Text("API key (optional)")
                } footer: {
                    Text("If your agency needs an API key, add it here. It’s sent with every request to these links.")
                }
            }
            .navigationTitle("Your Agency’s Feeds")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", action: app.backToWelcome)
                }
            }
            .safeAreaInset(edge: .bottom) {
                Button(action: app.submitFeeds) {
                    Text("Download and Build the Map")
                        .frame(maxWidth: .infinity)
                }
                .primaryButton()
                .padding(.horizontal, 16)
                .padding(.vertical, 12)
                .background(.bar)
            }
        }
    }
}

/// A labelled link (or key) field, with its problem below it.
private struct LinkField: View {
    let label: String
    @Binding var text: String
    let prompt: String
    let error: String?
    var isURL = true

    init(_ label: String, text: Binding<String>, prompt: String, error: String?, isURL: Bool = true) {
        self.label = label
        _text = text
        self.prompt = prompt
        self.error = error
        self.isURL = isURL
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label)
                .font(.footnote)
                .foregroundStyle(.secondary)
            TextField(label, text: $text, prompt: Text(prompt))
                .keyboardType(isURL ? .URL : .default)
                .textContentType(isURL ? .URL : nil)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
                .labelsHidden()
            if let error {
                Text(error)
                    .font(.footnote)
                    .foregroundStyle(Color.statusEarly)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}
