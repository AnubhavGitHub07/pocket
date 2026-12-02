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

        reveal(app.buttons["want-more"], in: app).tap()
        let keepUsing = app.buttons.matching(NSPredicate(format: "label CONTAINS 'OBA Pocket'")).firstMatch
        XCTAssertTrue(keepUsing.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Want more") }
        reveal(keepUsing, in: app).tap()

        reveal(app.buttons["use-my-feeds"], in: app).tap()
        XCTAssertTrue(app.navigationBars.firstMatch.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Your Agency's Feeds") }
        app.navigationBars.buttons.firstMatch.tap()

        XCTAssertTrue(trySeattle.waitForExistence(timeout: 5))
        reveal(trySeattle, in: app).tap()
        let showMap = app.buttons["show-map"]
        XCTAssertTrue(showMap.waitForExistence(timeout: 10))
        if audit { try self.audit(app, "Building your map") }
        reveal(showMap, in: app).tap()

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
        reveal(save, in: app).tap()
        XCTAssertTrue(save.isSelected)

        reveal(app.buttons["all-arrivals"], in: app).tap()
        XCTAssertTrue(app.buttons["route-all"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.buttons["route-all"].isSelected)
        if audit { try self.audit(app, "All Arrivals") }
        // The first route's filter (at the largest text size the pin tapped
        // may be a neighbouring stop's, so not necessarily route 10).
        let route = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'route-' AND identifier != 'route-all'")).firstMatch
        route.tap()
        XCTAssertTrue(route.isSelected)
        app.navigationBars.buttons.firstMatch.tap()

        app.buttons["close-stop"].tap()
        XCTAssertTrue(app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'saved-stop-'")).firstMatch.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "My Stops") }

        app.buttons["settings"].tap()
        let done = app.buttons["settings-done"]
        XCTAssertTrue(done.waitForExistence(timeout: 5))
        if audit { try self.audit(app, "Settings") }
        done.tap()
    }

    /// Scrolls until `element` can be tapped: at the largest text sizes the
    /// buttons scroll with the screen.
    @MainActor
    private func reveal(_ element: XCUIElement, in app: XCUIApplication) -> XCUIElement {
        XCTAssertTrue(element.waitForExistence(timeout: 5))
        for _ in 0..<6 where !element.isHittable {
            app.swipeUp()
        }
        return element
    }

    /// Fails on any accessibility problem the audit finds, except the
    /// documented false positives below.
    @MainActor
    private func audit(_ app: XCUIApplication, _ screen: String) throws {
        // Let the screen's transition (and a large title's) finish first.
        sleep(2)
        let places = Places(
            navigationBars: app.navigationBars.allElementsBoundByIndex.map(\.frame),
            window: app.windows.firstMatch.frame
        )
        func describe(_ issue: XCUIAccessibilityAuditIssue) -> String {
            "\(screen): \(issue.auditType) \(issue.compactDescription) — \(issue.element?.debugDescription ?? issue.detailedDescription)"
        }
        // The audit scrolls a screen to reach what's below the fold, and can
        // judge text mid-scroll. So a first pass only notes what it finds;
        // if it found anything, a second pass, once the screen is still,
        // fails on whatever is still there.
        var found = false
        try app.performAccessibilityAudit { issue in
            if !Self.isKnownFalsePositive(issue, in: places) {
                found = true
                print("AUDIT (first pass) \(describe(issue))")
            }
            return true
        }
        guard found else { return }
        sleep(3)
        try app.performAccessibilityAudit { issue in
            let known = Self.isKnownFalsePositive(issue, in: places)
            if !known { print("AUDIT \(describe(issue))") }
            return known
        }
    }

    /// Where things are on the screen being audited.
    private struct Places {
        let navigationBars: [CGRect]
        let window: CGRect
    }

    /// Audit issues that aren't the app's to fix, each checked by hand.
    private static func isKnownFalsePositive(_ issue: XCUIAccessibilityAuditIssue, in places: Places) -> Bool {
        guard let element = issue.element else { return false }
        let navigationBars = places.navigationBars
        // Navigation bar buttons stop growing at the largest sizes by
        // design: iOS shows them in the Large Content Viewer instead.
        let inNavigationBar = navigationBars.contains { $0.intersects(element.frame) }
        if issue.auditType == .dynamicType, inNavigationBar {
            return true
        }
        // The audit samples the bar's Liquid Glass behind its buttons and
        // reports black-on-near-white text (Cancel) as failing contrast;
        // checked by eye in screenshots, in light, dark and Increase Contrast.
        if issue.auditType == .contrast, inNavigationBar, element.elementType == .button {
            return true
        }
        // MapKit's own "Legal" link on the map, in any language: the app
        // can't resize it, and the app's own links are full list rows.
        if issue.auditType == .hitRegion, element.elementType == .link, element.frame.height < 20 {
            return true
        }
        // All Arrivals' invitation to the full app: grey and green text on
        // the grey page, measured in screenshots at 5.8:1 and 5.5:1
        // (#5E5E63 and #3B6E1A on #F2F2F7), yet reported as nearly passing
        // whatever its colours (it stayed so in black and dark green).
        if issue.auditType == .contrast, element.identifier == "arrivals-want-more" {
            return true
        }
        // Text partly scrolled out of sight, past the bottom of the screen
        // or under a navigation bar: the audit judges the part it can't see.
        let underBar = element.elementType == .staticText
            && navigationBars.contains { $0.maxY > element.frame.minY && $0.minY < element.frame.minY }
        if issue.auditType == .contrast || issue.auditType == .textClipped,
           element.frame.maxY > places.window.maxY || underBar {
            return true
        }
        return false
    }
}
