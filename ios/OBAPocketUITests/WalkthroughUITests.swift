import XCTest

/// Taps through the app with made-up Seattle data (`-demo`): Welcome,
/// Building your map, the map, a stop, Save, All Arrivals, Settings. Runs in
/// English, in Arabic (right to left), and at the largest accessibility text
/// size, with an accessibility audit of each screen.
final class WalkthroughUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    @MainActor
    func testSetUpSaveAStopAndSeeAllArrivals() throws {
        let app = launch()

        // Welcome.
        XCTAssertTrue(app.staticTexts["OneBusAway Pocket"].waitForExistence(timeout: 5))
        app.buttons["Try It with Seattle, King County Metro, set up for you"].tap()

        // Building your map.
        XCTAssertTrue(app.staticTexts["Building your map"].waitForExistence(timeout: 5))
        let showMap = app.buttons["Show the Map"]
        XCTAssertTrue(showMap.waitForExistence(timeout: 10))
        showMap.tap()

        // The map, with My Stops empty.
        XCTAssertTrue(app.staticTexts["None saved yet"].waitForExistence(timeout: 5))
        let pin = app.buttons["stop-1108"]
        XCTAssertTrue(pin.waitForExistence(timeout: 10))
        XCTAssertEqual(pin.label, "Pike St & 4th Ave")
        XCTAssertEqual(pin.value as? String, "Eastbound · Stop 1108")
        pin.tap()

        // The selected stop.
        XCTAssertTrue(app.staticTexts["Eastbound · Stop 1108"].waitForExistence(timeout: 5))
        let capitolHill = app.otherElements.matching(NSPredicate(format: "label BEGINSWITH '10 to Capitol Hill, in 4 minutes'")).firstMatch
        XCTAssertTrue(capitolHill.waitForExistence(timeout: 5))
        app.buttons["Save Stop"].tap()
        XCTAssertTrue(app.buttons["Saved"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["Saved"].isSelected)

        // All Arrivals, filtered to one route.
        app.buttons["All Arrivals"].tap()
        XCTAssertTrue(app.navigationBars["Pike St & 4th Ave"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Buses from 5 minutes ago to 35 minutes from now."].exists)
        let madisonPark = app.otherElements.matching(NSPredicate(format: "label BEGINSWITH '11 to Madison Park'")).firstMatch
        XCTAssertTrue(madisonPark.waitForExistence(timeout: 5))
        let route10 = app.buttons["Route 10"]
        XCTAssertFalse(route10.isSelected)
        route10.tap()
        XCTAssertTrue(route10.isSelected)
        XCTAssertFalse(app.buttons["All routes"].isSelected)
        XCTAssertFalse(madisonPark.waitForExistence(timeout: 1))
        XCTAssertTrue(app.buttons["Saved"].exists)

        // Back on the map, the stop is in My Stops.
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Close"].tap()
        XCTAssertTrue(app.staticTexts["Pike St & 4th Ave"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.staticTexts["None saved yet"].exists)
    }

    /// The whole walkthrough at the largest text size, auditing each screen.
    @MainActor
    func testLargestTextSize() throws {
        let app = launch(extra: ["-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL"])
        try walkThrough(app, audit: true)
    }

    /// The whole walkthrough in Arabic, right to left, auditing each screen.
    @MainActor
    func testArabic() throws {
        let app = launch(extra: ["-AppleLanguages", "(ar)", "-AppleLocale", "ar_EG"])
        try walkThrough(app, audit: true) {
            // Translated: no English left on the map's panel.
            XCTAssertFalse(app.staticTexts["None saved yet"].exists)
            XCTAssertFalse(app.buttons["All Arrivals"].exists)
        }
    }

    /// The whole walkthrough in the default language, auditing each screen.
    @MainActor
    func testAccessibilityAudits() throws {
        try walkThrough(launch(), audit: true)
    }

    // MARK: Helpers

    private func launch(extra: [String] = []) -> XCUIApplication {
        let app = XCUIApplication()
        app.launchArguments = ["-demo"] + extra
        app.launch()
        return app
    }

    /// Welcome, Want More, the feed form, setup, the map, a stop, All
    /// Arrivals, and Settings, found by identifier so it works in any
    /// language.
    @MainActor
    private func walkThrough(_ app: XCUIApplication, audit: Bool, onMap: () -> Void = {}) throws {
        let trySeattle = app.buttons["try-seattle"]
        XCTAssertTrue(trySeattle.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Welcome") }

        app.buttons["want-more"].tap()
        let keepUsing = app.buttons.matching(NSPredicate(format: "label CONTAINS 'OBA Pocket'")).firstMatch
        XCTAssertTrue(keepUsing.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Want more") }
        keepUsing.tap()

        app.buttons["use-my-feeds"].tap()
        XCTAssertTrue(app.textFields.firstMatch.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Your Agency's Feeds") }
        app.navigationBars.buttons.firstMatch.tap()

        XCTAssertTrue(trySeattle.waitForExistence(timeout: 5))
        trySeattle.tap()
        let showMap = app.buttons["show-map"]
        XCTAssertTrue(showMap.waitForExistence(timeout: 10))
        if audit { try self.audit(app, "Building your map") }
        showMap.tap()

        XCTAssertTrue(app.buttons["my-stops"].waitForExistence(timeout: 5))
        let pin = app.buttons["stop-1108"]
        XCTAssertTrue(pin.waitForExistence(timeout: 10))
        if audit { try self.audit(app, "Map") }
        onMap()
        pin.tap()

        let save = app.buttons["save-stop"]
        XCTAssertTrue(save.waitForExistence(timeout: 5))
        XCTAssertFalse(save.isSelected)
        if audit { try self.audit(app, "Selected stop") }
        save.tap()
        XCTAssertTrue(save.isSelected)

        app.buttons["all-arrivals"].tap()
        XCTAssertTrue(app.buttons["route-all"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["route-all"].isSelected)
        if audit { try self.audit(app, "All Arrivals") }
        app.buttons["route-10"].tap()
        XCTAssertTrue(app.buttons["route-10"].isSelected)
        app.navigationBars.buttons.firstMatch.tap()

        app.buttons["close-stop"].tap()
        XCTAssertTrue(app.buttons["saved-stop-1108"].waitForExistence(timeout: 5))
        if audit { try self.audit(app, "My Stops") }

        app.buttons["settings"].tap()
        let done = app.buttons["settings-done"]
        XCTAssertTrue(done.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Settings") }
        done.tap()
    }

    /// Fails on any accessibility problem the audit finds, except the
    /// documented false positives below.
    @MainActor
    private func audit(_ app: XCUIApplication, _ screen: String) throws {
        try app.performAccessibilityAudit { issue in
            let known = Self.isKnownFalsePositive(issue)
            if !known {
                print("AUDIT \(screen): \(issue.auditType) \(issue.compactDescription) — \(issue.element?.debugDescription ?? "no element")")
            }
            return known
        }
    }

    /// Audit issues that aren't the app's to fix.
    private static func isKnownFalsePositive(_ issue: XCUIAccessibilityAuditIssue) -> Bool {
        // MapKit's own legal and map-control views.
        if let element = issue.element, element.identifier.hasPrefix("MKAttribution") || element.label == "Legal" {
            return true
        }
        return false
    }
}
