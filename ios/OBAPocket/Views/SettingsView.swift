import SwiftUI

/// Settings: the feed, Update Now, storage, and starting over.
struct SettingsView: View {
    let app: AppModel
    let settings: SettingsModel
    @Environment(\.dismiss) private var dismiss
    @State private var confirmsStartOver = false
    @State private var showsWantMore = false
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        NavigationStack {
            List {
                Section {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(settings.agencyName)
                            .font(.headline)
                        Text(settings.realtimeLine)
                            .font(.footnote)
                            .foregroundStyle(Color.secondaryText)
                    }
                    .accessibilityElement(children: .combine)

                    // Side by side, or stacked when the text is very large.
                    let layout = typeSize.isAccessibilitySize
                        ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
                        : AnyLayout(HStackLayout(spacing: 12))
                    layout {
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Schedule and map", comment: "Settings: the downloaded schedule and stop map.")
                            Text(settings.updateStatus ?? settings.scheduleLine)
                                .font(.footnote)
                                .foregroundStyle(settings.updateFailure != nil ? Color.statusEarly : Color.secondaryText)
                        }
                        .accessibilityElement(children: .combine)
                        if !typeSize.isAccessibilitySize { Spacer() }
                        if settings.isUpdating {
                            ProgressView()
                                .accessibilityLabel(Text("Updating", comment: "VoiceOver: the schedule is being downloaded again."))
                        } else {
                            Button {
                                Task { await settings.updateNow() }
                            } label: {
                                Text("Update Now", comment: "Settings button: download the latest schedule.")
                            }
                            .accessibilityHint(Text("Downloads the latest schedule and rebuilds the map", comment: "VoiceOver hint for Update Now."))
                            .buttonStyle(.bordered)
                            .buttonBorderShape(.capsule)
                            // Not while Start Over is deleting the schedule.
                            .disabled(app.isChangingAgency)
                        }
                    }

                    LabeledContent {
                        Text(settings.storage)
                    } label: {
                        Text("Storage used", comment: "Settings: how much space the schedule and map take on the iPhone.")
                    }
                } header: {
                    Text("Feed", comment: "Settings section header: the agency’s data feeds.")
                }

                Section {
                    Button {
                        showsWantMore = true
                    } label: {
                        Text("Get the Full OneBusAway", comment: "Settings button. Keep “OneBusAway” as is.")
                    }
                    Link(destination: URL(string: "https://github.com/OneBusAway/pocket")!) {
                        LabeledContent {
                            Text(verbatim: "Apache 2.0")
                        } label: {
                            Text("Open Source on GitHub", comment: "Settings link to the app’s source code. Keep “GitHub” as is.")
                        }
                    }
                    Button(role: .destructive) {
                        confirmsStartOver = true
                    } label: {
                        Text("Change Agency (Start Over)", comment: "Settings button: delete everything and choose another agency.")
                            // The system red is short of 4.5:1 on white.
                            .foregroundStyle(Color.statusEarly)
                    }
                    // Not while Update Now is downloading.
                    .disabled(settings.isUpdating || app.isChangingAgency)
                    .confirmationDialog(
                        Text("Start over with a different agency?", comment: "Confirmation title for Change Agency."),
                        isPresented: $confirmsStartOver,
                        titleVisibility: .visible
                    ) {
                        Button(role: .destructive) {
                            Task { await app.changeAgency() }
                        } label: {
                            Text("Start Over", comment: "Confirmation button: delete everything and choose another agency.")
                        }
                    } message: {
                        Text("This removes the map, the schedule, and your saved stops from this iPhone.", comment: "Confirmation message for Change Agency.")
                    }
                } header: {
                    Text("About", comment: "Settings section header.")
                }

                if let problem = settings.problem ?? app.problem {
                    Section {
                        Text(problem).foregroundStyle(Color.statusEarly)
                    }
                }
            }
            // The system's grey for headers and values is a little too faint.
            .foregroundStyle(Color.primary, Color.secondaryText)
            .navigationTitle(Text("Settings", comment: "Settings screen’s title."))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button {
                        dismiss()
                    } label: {
                        Text("Done", comment: "Button: close Settings.")
                    }
                    .accessibilityIdentifier("settings-done")
                }
            }
            .announces(settings.update?.announcement)
            .announces(settings.updateFailure)
            .announces(settings.problem ?? app.problem)
            .task { await settings.load() }
            .sheet(isPresented: $showsWantMore) {
                WantMoreView(isSeattle: app.isSeattle)
            }
        }
    }
}
