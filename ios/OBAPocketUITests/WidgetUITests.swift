import XCTest

/// Puts the widget on the Home Screen with the real King County Metro feed
/// and saves screenshots: stop 431 (3rd Ave & Pike St) opened through the
/// widget's link and saved, the widget, and the app after tapping it. Needs
/// the network, and a few minutes the first time. Skipped unless
/// WIDGET_UI_DIR is set:
///
///     TEST_RUNNER_WIDGET_UI_DIR=/tmp/widget-ui xcodebuild test ... \
///       -only-testing:OBAPocketUITests/WidgetUITests
final class WidgetUITests: XCTestCase {
    private var dir = ""
    private var step = 0

    @MainActor
    func testWidgetOnHomeScreen() throws {
        guard let dir = ProcessInfo.processInfo.environment["WIDGET_UI_DIR"] else {
            throw XCTSkip("Set WIDGET_UI_DIR to save screenshots.")
        }
        self.dir = dir
        try FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)

        let app = XCUIApplication()
        app.launch()
        let trySeattle = app.buttons["try-seattle"]
        if trySeattle.waitForExistence(timeout: 10) {
            trySeattle.tap()
            let showMap = app.buttons["show-map"]
            XCTAssertTrue(showMap.waitForExistence(timeout: 900))
            showMap.tap()
        }
        XCTAssertTrue(app.buttons["my-stops"].waitForExistence(timeout: 20))

        // The widget's link opens the stop.
        app.open(URL(string: "obapocket://stop?id=431")!)
        let save = app.buttons["save-stop"]
        XCTAssertTrue(save.waitForExistence(timeout: 20))
        if !save.isSelected { save.tap() }
        sleep(2)
        shoot("app-stop-431")

        let springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        XCUIDevice.shared.press(.home)
        sleep(2)
        // An empty spot on the first page.
        springboard.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.72)).press(forDuration: 2)
        sleep(1)
        shoot("jiggle")
        try tap(springboard, ["Edit", "edit"], "edit")
        try tap(springboard, ["Add Widget", "add-widget"], "add-widget")
        sleep(2)
        let search = springboard.searchFields.firstMatch
        if search.waitForExistence(timeout: 5) {
            search.tap()
            search.typeText("OBA Pocket")
            sleep(2)
        }
        shoot("gallery")
        let entry = springboard.staticTexts["OBA Pocket"].firstMatch
        XCTAssertTrue(entry.waitForExistence(timeout: 10), dump(springboard))
        entry.tap()
        sleep(2)
        shoot("gallery-small")
        // The medium size is the next page.
        springboard.swipeLeft()
        sleep(1)
        shoot("gallery-medium")
        try tap(springboard, ["Add Widget"], "add-widget-button")
        sleep(2)
        try? tap(springboard, ["Done"], "done")
        sleep(5)
        shoot("home-screen")

        // Tapping the widget opens the app at the stop.
        let widget = springboard.descendants(matching: .any)
            .matching(NSPredicate(format: "label CONTAINS '3rd Ave & Pike St'")).firstMatch
        XCTAssertTrue(widget.waitForExistence(timeout: 30), dump(springboard))
        widget.tap()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 10))
        XCTAssertTrue(app.buttons["save-stop"].waitForExistence(timeout: 10))
        sleep(2)
        shoot("app-from-widget")
    }

    private func shoot(_ name: String) {
        step += 1
        let png = XCUIScreen.main.screenshot().pngRepresentation
        FileManager.default.createFile(atPath: String(format: "%@/%02d-%@.png", dir, step, name), contents: png)
    }

    private func tap(_ app: XCUIApplication, _ labels: [String], _ name: String) throws {
        for label in labels {
            // Some labels start with a space (" Add Widget").
            let button = app.buttons.matching(NSPredicate(format: "label ==[c] %@ OR label ENDSWITH %@", label, " " + label)).firstMatch
            if button.waitForExistence(timeout: 3) {
                button.tap()
                sleep(1)
                shoot(name)
                return
            }
        }
        XCTFail("No \(labels) button.\n" + dump(app))
        throw XCTSkip("Stopped at \(name)")
    }

    private func dump(_ app: XCUIApplication) -> String {
        let text = app.debugDescription
        FileManager.default.createFile(atPath: "\(dir)/hierarchy-\(step).txt", contents: Data(text.utf8))
        return "Hierarchy saved."
    }
}
