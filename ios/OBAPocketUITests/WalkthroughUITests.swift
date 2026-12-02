import XCTest

/// Taps through the app with made-up Seattle data (`-demo`): Welcome,
/// Building your map, the map, a stop, Save, All Arrivals.
final class WalkthroughUITests: XCTestCase {
    override func setUp() {
        continueAfterFailure = false
    }

    @MainActor
    func testSetUpSaveAStopAndSeeAllArrivals() {
        let app = XCUIApplication()
        app.launchArguments = ["-demo"]
        app.launch()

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
        pin.tap()

        // The selected stop.
        XCTAssertTrue(app.staticTexts["Eastbound · Stop 1108"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Capitol Hill"].firstMatch.waitForExistence(timeout: 5))
        app.buttons["Save Stop"].tap()
        XCTAssertTrue(app.buttons["Saved"].waitForExistence(timeout: 5))

        // All Arrivals, filtered to one route.
        app.buttons["All Arrivals"].tap()
        XCTAssertTrue(app.navigationBars["Pike St & 4th Ave"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Buses from 5 minutes ago to 35 minutes from now."].exists)
        let madisonPark = app.otherElements.matching(NSPredicate(format: "label BEGINSWITH '11 to Madison Park'")).firstMatch
        XCTAssertTrue(madisonPark.waitForExistence(timeout: 5))
        app.buttons["10"].tap()
        XCTAssertFalse(madisonPark.waitForExistence(timeout: 1))
        XCTAssertTrue(app.buttons["Saved"].exists)

        // Back on the map, the stop is in My Stops.
        app.navigationBars.buttons.firstMatch.tap()
        app.buttons["Close"].tap()
        XCTAssertTrue(app.staticTexts["Pike St & 4th Ave"].waitForExistence(timeout: 5))
        XCTAssertFalse(app.staticTexts["None saved yet"].exists)
    }
}
