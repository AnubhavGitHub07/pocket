import SwiftUI

/// A route's name in its colours: "E Line" on red.
struct RouteBadge: View {
    let route: String
    let colors: RouteBadgeColors?
    var compact = false
    var dimmed = false

    var body: some View {
        Text(route)
            .font((compact ? Font.footnote : .subheadline).weight(.bold))
            .lineLimit(1)
            .minimumScaleFactor(0.7)
            .foregroundStyle(colors.map { Color($0.text) } ?? Color(.systemBackground))
            .padding(.horizontal, 6)
            .frame(minWidth: compact ? 48 : 52, minHeight: compact ? 24 : 28)
            // Routes without a colour of their own: the reverse of the text.
            .background(colors.map { Color($0.background) } ?? Color.primary, in: .rect(cornerRadius: compact ? 5 : 6))
            .opacity(dimmed ? 0.45 : 1)
    }
}

/// One bus: badge, where it's going, when, and how it's running.
struct ArrivalRowView: View {
    let row: ArrivalRow
    @Environment(\.dynamicTypeSize) private var typeSize

    var body: some View {
        Group {
            if typeSize.isAccessibilitySize {
                // Too big for one line: badge and minutes, then the words.
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        badge
                        Spacer(minLength: 4)
                        minutes
                    }
                    words
                }
            } else {
                HStack(spacing: 12) {
                    badge
                    words
                    Spacer(minLength: 4)
                    minutes
                }
            }
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(row.accessibilityLabel)
    }

    private var badge: some View {
        RouteBadge(route: row.route, colors: row.badge, dimmed: row.isCanceled)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(row.headsign)
                .font(.body)
                .strikethrough(row.isCanceled)
                .foregroundStyle(row.isCanceled ? .secondary : .primary)
                .lineLimit(typeSize.isAccessibilitySize ? nil : 2)
            Text(row.detail)
                .font(.footnote)
                .foregroundStyle(Color.tone(row.tone))
        }
    }

    private var minutes: some View {
        HStack(alignment: .firstTextBaseline, spacing: 2) {
            Text(row.minutes)
                .font(.title2.weight(.semibold))
                .monospacedDigit()
            if !row.unit.isEmpty {
                Text(row.unit)
                    .font(.footnote.weight(.medium))
            }
        }
        .foregroundStyle(Color.tone(row.minutesTone))
    }
}

/// A compact row for the selected stop: badge, headsign, "4 min".
struct CompactArrivalRowView: View {
    let row: ArrivalRow

    var body: some View {
        HStack(spacing: 10) {
            RouteBadge(route: row.route, colors: row.badge, compact: true, dimmed: row.isCanceled)
            Text(row.headsign)
                .font(.subheadline)
                .strikethrough(row.isCanceled)
                .foregroundStyle(row.isCanceled ? .secondary : .primary)
                .lineLimit(1)
            Spacer(minLength: 4)
            Text(row.shortMinutes)
                .font(.headline)
                .monospacedDigit()
                .foregroundStyle(Color.tone(row.minutesTone))
        }
        .frame(minHeight: 40)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(row.accessibilityLabel)
    }
}
