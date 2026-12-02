import SwiftUI

/// "Building your map": setup's three steps, with progress.
struct BuildingView: View {
    let setup: SetupModel
    let app: AppModel

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                Text(setup.kicker)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Color.accentColor)
                Text("Building your map")
                    .font(.title.bold())
                    .padding(.top, 4)
                    .accessibilityAddTraits(.isHeader)
                Text("This happens once. To get the latest schedule later, use Update Now in Settings.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                    .padding(.top, 8)
                    .padding(.bottom, 32)
                VStack(alignment: .leading, spacing: 22) {
                    ForEach(setup.steps) { step in
                        StepRow(step: step)
                    }
                }
                if case let .failed(message) = setup.phase {
                    Label(message, systemImage: "exclamationmark.triangle.fill")
                        .font(.callout)
                        .foregroundStyle(Color.statusEarly)
                        .padding(.top, 28)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 24)
            .padding(.top, 48)
        }
        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 10) {
                switch setup.phase {
                case .finished:
                    Button {
                        Task { await app.showMap() }
                    } label: {
                        Text("Show the Map").frame(maxWidth: .infinity)
                    }
                    .primaryButton()
                case .failed:
                    Button(action: app.retrySetup) {
                        Text("Try Again").frame(maxWidth: .infinity)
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
    }

    private var cancelButton: some View {
        Button(role: .cancel, action: app.cancelSetup) {
            Text("Cancel").frame(maxWidth: .infinity)
        }
        .secondaryButton()
        .tint(.primary)
    }
}

private struct StepRow: View {
    let step: SetupModel.Step

    var body: some View {
        HStack(alignment: .top, spacing: 14) {
            indicator
                .frame(width: 28, height: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(step.title)
                    .font(.body.weight(isActive ? .semibold : .regular))
                    .foregroundStyle(step.state == .waiting ? .secondary : .primary)
                Text(detail)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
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

    private var isActive: Bool {
        if case .active = step.state { return true }
        return false
    }

    private var detail: String {
        switch step.state {
        case .waiting: "Waiting"
        case let .active(detail, _), let .done(detail), let .unavailable(detail), let .skipped(detail): detail
        }
    }

    private var accessibilityValue: String {
        switch step.state {
        case .waiting: ""
        case let .active(_, fraction?): fraction.formatted(.percent.precision(.fractionLength(0)))
        case .active: "In progress"
        case .done: "Done"
        case .unavailable: "Not available"
        case .skipped: "Skipped"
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
                .font(.system(size: 14, weight: .bold))
                .foregroundStyle(.white)
                .frame(width: 28, height: 28)
                .background(Color.brandFill, in: .circle)
        case .unavailable:
            Image(systemName: "exclamationmark.circle.fill")
                .font(.system(size: 26))
                .foregroundStyle(Color.statusScheduled)
        case .skipped:
            Image(systemName: "minus.circle.fill")
                .font(.system(size: 26))
                .foregroundStyle(Color.statusScheduled)
        }
    }
}
