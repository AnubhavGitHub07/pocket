import Foundation
import SwiftUI
import Testing
import WidgetKit
@testable import OBAPocket

/// Renders the widget at each size, in light and dark, at the default and
/// a large text size, for checking layouts by eye. Off unless the
/// `WIDGET_SCREENSHOTS` build setting names a directory (the scheme passes
/// it on); pick the language with
/// xcodebuild's `-testLanguage`:
///
///     xcodebuild test ... -only-testing:OBAPocketTests/WidgetScreenshotTests \
///       -testLanguage ar WIDGET_SCREENSHOTS=/tmp/widget
@MainActor
struct WidgetScreenshotTests {
    nonisolated static let directory = ProcessInfo.processInfo.environment["WIDGET_SCREENSHOTS"].flatMap { $0.isEmpty ? nil : $0 }

    /// iPhone 18 Pro's widget sizes, in points.
    nonisolated static let sizes: [(WidgetFamily, String, CGSize)] = [
        (.systemSmall, "small", CGSize(width: 170, height: 170)),
        (.systemMedium, "medium", CGSize(width: 364, height: 170)),
        (.accessoryRectangular, "rectangular", CGSize(width: 172, height: 76)),
    ]

    @Test(.enabled(if: directory != nil, "Set WIDGET_SCREENSHOTS to a directory"))
    func renderEveryState() throws {
        let dir = URL(filePath: try #require(Self.directory))
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let now = Date(unixTime: evening)
        let board = StopWidgetEntry.placeholder(now: now)
        guard case let .board(full) = board.content else { return }
        let states: [(String, StopWidgetContent)] = [
            ("board", board.content),
            ("nobuses", .board(StopWidgetBoard(stopID: "431", title: full.title, rows: [], isLive: false, asOf: full.asOf))),
            ("notsetup", .notSetUp),
            ("nosaved", .noSavedStops),
            ("unavailable", .unavailable(stopID: "431")),
            ("gone", .gone(stopID: "431")),
        ]
        let language = Locale.current.language.languageCode?.identifier ?? "en"
        let rtl = Locale.current.language.characterDirection == .rightToLeft
        for (family, name, size) in Self.sizes {
            for (state, content) in states {
                for scheme in [ColorScheme.light, .dark] {
                    for (typeName, typeSize) in [("default", DynamicTypeSize.large), ("ax", .accessibility2)] {
                        let accessory = family == .accessoryRectangular
                        let view = StopWidgetView(entry: StopWidgetEntry(date: now, content: content), family: family)
                            .padding(accessory ? 0 : 16)
                            .frame(width: size.width, height: size.height)
                            .background(accessory ? Color.black.opacity(0.6) : Color(.systemBackground))
                            .foregroundStyle(accessory ? Color.white : Color.primary)
                            .clipShape(.rect(cornerRadius: accessory ? 12 : 22))
                            .padding(12)
                            .background(scheme == .dark ? Color.black : Color(white: 0.85))
                            .environment(\.colorScheme, scheme)
                            .environment(\.dynamicTypeSize, typeSize)
                            .environment(\.layoutDirection, rtl ? .rightToLeft : .leftToRight)
                        let renderer = ImageRenderer(content: view)
                        renderer.scale = 3
                        let png = try #require(renderer.uiImage?.pngData())
                        let file = "\(language)-\(name)-\(state)-\(scheme == .dark ? "dark" : "light")-\(typeName).png"
                        try png.write(to: dir.appending(path: file))
                    }
                }
            }
        }
    }
}
