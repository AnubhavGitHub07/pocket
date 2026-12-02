import SwiftUI
import WidgetKit

/// The Home Screen and Lock Screen widget: a saved stop's next buses. In the
/// app's module (the widget extension compiles it too) so the app's tests
/// can render it.
struct StopWidgetView: View {
    let entry: StopWidgetEntry
    let family: WidgetFamily

    var body: some View {
        content
            // Past this, the small size can't fit a stop and its next bus;
            // the Lock Screen sizes grow further, dropping lines to fit.
            .dynamicTypeSize(...(family.isAccessory ? .accessibility3 : .xxxLarge))
            .widgetURL(entry.content.url)
    }

    @ViewBuilder private var content: some View {
        switch (entry.content, family) {
        case let (.board(board), .accessoryInline):
            InlineBoard(board: board)
        case let (.board(board), .accessoryRectangular):
            RectangularBoard(board: board)
        case let (.board(board), .systemMedium):
            MediumBoard(board: board)
        case let (.board(board), _):
            SmallBoard(board: board)
        case (_, .accessoryInline):
            Text(message)
        default:
            WidgetMessage(text: message, compact: family == .accessoryRectangular)
        }
    }

    private var message: String {
        switch entry.content {
        case .notSetUp:
            String(localized: "Open OBA Pocket to set up your city", comment: "Widget, before an agency is set up. Keep “OBA Pocket” (the app’s name) as is.")
        case .noSavedStops:
            String(localized: "Save a stop in OBA Pocket to see it here", comment: "Widget, before the rider saves a stop. Keep “OBA Pocket” (the app’s name) as is.")
        case .unavailable, .board:
            String(localized: "Couldn’t get times", comment: "My Stops: the saved stops’ arrival times failed to load.")
        }
    }
}

private extension WidgetFamily {
    var isAccessory: Bool {
        self == .accessoryRectangular || self == .accessoryInline || self == .accessoryCircular
    }
}

/// "As of 8:52 PM": widgets refresh when iOS allows, so the time always shows.
private func asOfText(_ board: StopWidgetBoard) -> Text {
    Text("As of \(board.asOf)", comment: "Widget: when its bus times were fetched. The variable is a time, such as 8:52 PM.")
}

private var noBusesText: Text { Text(ArrivalWindow.noBuses) }

/// The first bus that's coming (not canceled), and the rest after it.
private func split(_ rows: [ArrivalRow]) -> (first: ArrivalRow, rest: [ArrivalRow])? {
    guard let index = rows.firstIndex(where: { !$0.isCanceled }) else { return nil }
    var rest = rows
    let first = rest.remove(at: index)
    return (first, rest)
}

/// The stop's name, as the agency writes it.
private struct StopTitle: View {
    let title: String
    let font: Font

    var body: some View {
        Text(verbatim: title)
            .font(font)
            .lineLimit(1)
            .accessibilityAddTraits(.isHeader)
    }
}

/// Small: the next bus large, how it's running, then the two after it.
private struct SmallBoard: View {
    let board: StopWidgetBoard

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            StopTitle(title: board.title, font: .caption.weight(.semibold))
            if let coming = split(board.rows) {
                // As many of the following buses as fit the text size.
                ViewThatFits(in: .vertical) {
                    buses(coming.first, Array(coming.rest.prefix(2)))
                    buses(coming.first, Array(coming.rest.prefix(1)))
                    buses(coming.first, [])
                }
            } else {
                noBusesText
                    .font(.caption)
                    .foregroundStyle(Color.secondaryText)
                Spacer(minLength: 0)
            }
            asOfText(board)
                .font(.caption2)
                .foregroundStyle(Color.secondaryText)
                .lineLimit(2)
                .fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .combine)
    }

    private func badge(_ row: ArrivalRow) -> some View {
        RouteBadge(route: row.route, colors: row.badge, compact: true)
    }

    private func minutes(_ row: ArrivalRow) -> some View {
        MinutesText(row: row, numberFont: .title.weight(.semibold), unitFont: .caption.weight(.medium))
    }

    private func buses(_ first: ArrivalRow, _ next: [ArrivalRow]) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            VStack(alignment: .leading, spacing: 0) {
                // The minutes go under the badge when both won't fit on a
                // line (long words for "min", large text).
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .center, spacing: 6) {
                        badge(first).fixedSize()
                        Spacer(minLength: 0)
                        minutes(first)
                    }
                    VStack(alignment: .leading, spacing: 0) {
                        badge(first)
                        minutes(first)
                    }
                }
                Text(first.status)
                    .font(.caption2.weight(.medium))
                    .foregroundStyle(Color.tone(first.tone))
                    .lineLimit(1)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(first.accessibilityLabel)
            ForEach(next) { row in
                HStack(spacing: 4) {
                    Text(verbatim: row.route)
                        .font(.caption2.weight(.bold))
                        .strikethrough(row.isCanceled)
                        .lineLimit(1)
                        .environment(\.layoutDirection, .leftToRight)
                    Spacer(minLength: 2)
                    Text(row.minutes)
                        .font(.caption2.weight(.semibold))
                        .monospacedDigit()
                        .foregroundStyle(Color.tone(row.minutesTone))
                        .lineLimit(1)
                        .fixedSize()
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(row.accessibilityLabel)
            }
            Spacer(minLength: 0)
        }
    }
}

/// Medium: up to four buses, each with its badge, headsign and minutes.
private struct MediumBoard: View {
    let board: StopWidgetBoard

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline) {
                StopTitle(title: board.title, font: .subheadline.weight(.semibold))
                Spacer(minLength: 8)
                asOfText(board)
                    .font(.caption2)
                    .foregroundStyle(Color.secondaryText)
                    .lineLimit(1)
                    .layoutPriority(1)
            }
            if board.rows.isEmpty {
                noBusesText
                    .font(.subheadline)
                    .foregroundStyle(Color.secondaryText)
                Spacer(minLength: 0)
            } else {
                ViewThatFits(in: .vertical) {
                    ForEach([4, 3, 2, 1], id: \.self) { count in
                        rows(Array(board.rows.prefix(count)))
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .combine)
    }

    private func rows(_ rows: [ArrivalRow]) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(rows) { row in
                HStack(spacing: 8) {
                    RouteBadge(route: row.route, colors: row.badge, compact: true, dimmed: row.isCanceled)
                    Text(verbatim: row.headsign)
                        .font(.footnote)
                        .strikethrough(row.isCanceled)
                        .foregroundStyle(row.isCanceled ? Color.secondaryText : Color.primary)
                        .lineLimit(1)
                    Spacer(minLength: 4)
                    MinutesText(row: row, numberFont: .headline, unitFont: .caption.weight(.medium))
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(row.accessibilityLabel)
            }
            Spacer(minLength: 0)
        }
    }
}

/// Lock Screen, rectangular: the next bus, where it's going, and the time.
private struct RectangularBoard: View {
    let board: StopWidgetBoard

    var body: some View {
        // At large text sizes, the headsign and then the time give way.
        ViewThatFits(in: .vertical) {
            lines(headsign: true, asOf: true)
            lines(headsign: false, asOf: true)
            lines(headsign: false, asOf: false)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .accessibilityElement(children: .combine)
    }

    private func lines(headsign: Bool, asOf: Bool) -> some View {
        VStack(alignment: .leading, spacing: 0) {
            if let first = split(board.rows)?.first {
                HStack(spacing: 4) {
                    Text(verbatim: first.route)
                        .fontWeight(.bold)
                        .environment(\.layoutDirection, .leftToRight)
                    Spacer(minLength: 2)
                    Text(first.minutes).monospacedDigit().fixedSize()
                }
                .font(.headline)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(first.accessibilityLabel)
                if headsign {
                    Text(verbatim: first.headsign)
                        .font(.caption)
                        .accessibilityHidden(true)
                }
            } else {
                StopTitle(title: board.title, font: .headline)
                if headsign { noBusesText.font(.caption) }
            }
            if asOf {
                asOfText(board).font(.caption2)
            }
        }
        .lineLimit(1)
    }
}

/// Lock Screen, one line above the clock: "E Line · 4 min".
private struct InlineBoard: View {
    let board: StopWidgetBoard

    var body: some View {
        if let first = split(board.rows)?.first {
            Text(verbatim: "\(first.route) · \(first.minutes)")
                .accessibilityLabel(first.accessibilityLabel)
        } else {
            noBusesText
        }
    }
}

/// Why there are no buses to show, with the app's bus.
private struct WidgetMessage: View {
    let text: String
    let compact: Bool

    var body: some View {
        // The bus gives way to the words at large text sizes.
        ViewThatFits(in: .vertical) {
            message(bus: !compact)
            message(bus: false)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func message(bus: Bool) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            if bus {
                Image(systemName: "bus.fill")
                    .font(.title2)
                    .foregroundStyle(Color(Palette.accent))
                    .accessibilityHidden(true)
            }
            if compact {
                // The Lock Screen size is short: shrink rather than clip.
                Text(text)
                    .font(.caption)
                    .minimumScaleFactor(0.5)
            } else {
                Text(text)
                    .font(.footnote.weight(.medium))
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }
}
