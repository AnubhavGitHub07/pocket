import SwiftUI

/// "Building your map": setup's three steps, with progress.
struct BuildingView: View {
    let setup: SetupModel
    let app: AppModel

    var body: some View {
        ScrollingScreen {
            VStack(alignment: .leading, spacing: 0) {
                Text(setup.kicker)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Color.accentColor)
                Text("Building your map", comment: "Setup screen’s title.")
                    .font(.title.bold())
                    .padding(.top, 4)
                    .accessibilityAddTraits(.isHeader)
                Text("This happens once. To get the latest schedule later, use Update Now in Settings.",
                     comment: "Setup screen. “Update Now” and “Settings” are the names of a button and a screen.")
                    .font(.subheadline)
                    .foregroundStyle(Color.secondaryText)
                    .padding(.top, 8)
                    .padding(.bottom, 32)
                VStack(alignment: .leading, spacing: 22) {
                    ForEach(setup.steps) { step in
                        StepRow(step: step)
                    }
                }
                if case let .failed(message) = setup.phase {
                    Label {
                        Text(message)
                    } icon: {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .accessibilityHidden(true)
                    }
                    .font(.callout)
                    .foregroundStyle(Color.statusEarly)
                    .padding(.top, 28)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24)
            .padding(.top, 48)
        } actions: {
            VStack(spacing: 10) {
                switch setup.phase {
                case .finished:
                    Button {
                        Task { await app.showMap() }
                    } label: {
                        Text("Show the Map", comment: "Button, once setup has finished.").frame(maxWidth: .infinity)
                    }
                    .primaryButton()
                    .accessibilityIdentifier("show-map")
                case .failed:
                    Button(action: app.retrySetup) {
                        Text("Try Again", comment: "Button: run setup again after it failed.").frame(maxWidth: .infinity)
                    }
                    .primaryButton()
                    cancelButton
                case .running, .canceled:
                    // Hidden once the map is built: setup finishes anyway.
                    if setup.canCancel { cancelButton }
                }
            }
            .padding(.horizontal, 24)
            .padding(.bottom, 16)
            .background(.background)
        }
        .announces(setup.announcement)
        // The screen stays on while the map builds: once the phone locks,
        // iOS gives the download only half a minute more.
        .onChange(of: setup.phase == .running, initial: true) { _, running in
            UIApplication.shared.isIdleTimerDisabled = running
        }
        .onDisappear { UIApplication.shared.isIdleTimerDisabled = false }
    }

    private var cancelButton: some View {
        Button(role: .cancel, action: app.cancelSetup) {
            Text("Cancel", comment: "Button: stop setup.").frame(maxWidth: .infinity)
        }
        .secondaryButton()
        .tint(.primary)
    }
}

private struct StepRow: View {
    let step: SetupModel.Step
    @ScaledMetric(relativeTo: .body) private var indicatorSize: CGFloat = 28

    var body: some View {
        HStack(alignment: .top, spacing: 14) {
            indicator
                .frame(width: indicatorSize, height: indicatorSize)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                Text(step.title)
                    .font(.body.weight(step.isActive ? .semibold : .regular))
                    .foregroundStyle(step.state == .waiting ? Color.secondaryText : Color.primary)
                detail
                    .font(.footnote)
                    .foregroundStyle(Color.secondaryText)
                if case let .active(_, fraction) = step.state {
                    Group {
                        if let fraction {
                            ProgressView(value: fraction)
                        } else {
                            ProgressView(value: nil as Double?)
                        }
                    }
                    .tint(.brandFill)
                    .padding(.top, 6)
                    .accessibilityHidden(true)
                }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityValue(accessibilityValue)
    }

    private var detail: Text {
        switch step.state {
        case .waiting: Text("Waiting", comment: "Setup: a step that hasn’t started yet.")
        case let .active(detail, _), let .done(detail), let .unavailable(detail), let .skipped(detail): Text(detail)
        }
    }

    private var accessibilityValue: Text {
        switch step.state {
        case .waiting: Text(verbatim: "")
        case let .active(_, fraction?): Text(fraction, format: .percent.precision(.fractionLength(0)))
        case .active: Text("In progress", comment: "VoiceOver: a setup step under way.")
        case .done: Text("Finished", comment: "VoiceOver: a setup step that finished.")
        case .unavailable: Text("Not available", comment: "VoiceOver: real-time couldn’t be used.")
        case .skipped: Text("Skipped", comment: "VoiceOver: a setup step that wasn’t needed.")
        }
    }

    @ViewBuilder private var indicator: some View {
        switch step.state {
        case .waiting:
            Circle().strokeBorder(Color(.systemGray3), lineWidth: 2)
        case .active:
            Circle().strokeBorder(Color.brandFill, lineWidth: 2)
        case .done:
            Image(systemName: "checkmark")
                .font(.body.weight(.bold))
                .imageScale(.small)
                .foregroundStyle(.white)
                .frame(width: indicatorSize, height: indicatorSize)
                .background(Color.brandFill, in: .circle)
        case .unavailable:
            Image(systemName: "exclamationmark.circle.fill")
                .resizable()
                .foregroundStyle(Color.statusScheduled)
        case .skipped:
            Image(systemName: "minus.circle.fill")
                .resizable()
                .foregroundStyle(Color.statusScheduled)
        }
    }
}
