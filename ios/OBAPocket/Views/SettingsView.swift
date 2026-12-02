import SwiftUI

/// Settings: the feed, Update Now, storage, and starting over.
struct SettingsView: View {
    let app: AppModel
    let settings: SettingsModel
    @Environment(\.dismiss) private var dismiss
    @State private var confirmsStartOver = false
    @State private var showsWantMore = false

    var body: some View {
        NavigationStack {
            List {
                Section("Feed") {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(settings.agencyName)
                            .font(.headline)
                        Text(settings.realtimeLine)
                            .font(.footnote)
                            .foregroundStyle(.secondary)
                    }
                    .accessibilityElement(children: .combine)

                    HStack(spacing: 12) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Schedule and map")
                            Text(settings.updateStatus ?? settings.scheduleLine)
                                .font(.footnote)
                                .foregroundStyle(settings.updateFailure != nil ? Color.statusEarly : .secondary)
                        }
                        .accessibilityElement(children: .combine)
                        Spacer()
                        if settings.isUpdating {
                            ProgressView()
                                .accessibilityLabel("Updating")
                        } else {
                            Button("Update Now") {
                                Task { await settings.updateNow() }
                            }
                            .buttonStyle(.bordered)
                            .buttonBorderShape(.capsule)
                            // Not while Start Over is deleting the schedule.
                            .disabled(app.isChangingAgency)
                        }
                    }

                    LabeledContent("Storage used", value: settings.storage)
                }

                Section("About") {
                    Button("Get the Full OneBusAway") { showsWantMore = true }
                    Link(destination: URL(string: "https://github.com/OneBusAway/pocket")!) {
                        LabeledContent("Open Source on GitHub", value: "Apache 2.0")
                    }
                    Button("Change Agency (Start Over)", role: .destructive) {
                        confirmsStartOver = true
                    }
                    // Not while Update Now is downloading.
                    .disabled(settings.isUpdating || app.isChangingAgency)
                    .confirmationDialog(
                        "Start over with a different agency?",
                        isPresented: $confirmsStartOver,
                        titleVisibility: .visible
                    ) {
                        Button("Start Over", role: .destructive) {
                            Task { await app.changeAgency() }
                        }
                    } message: {
                        Text("This removes the map, the schedule, and your saved stops from this iPhone.")
                    }
                }

                if let problem = settings.problem ?? app.problem {
                    Section {
                        Text(problem).foregroundStyle(Color.statusEarly)
                    }
                }
            }
            .navigationTitle("Settings")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .task { await settings.load() }
            .sheet(isPresented: $showsWantMore) {
                WantMoreView(isSeattle: app.isSeattle)
            }
        }
    }
}
