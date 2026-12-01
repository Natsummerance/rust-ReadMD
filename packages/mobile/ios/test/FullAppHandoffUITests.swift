import XCTest

/// Runs the installed, complete ReadMD candidate. No fixture host or injected JS.
final class FullAppHandoffUITests: XCTestCase {
    private var app: XCUIApplication!
    private func named(_ english: String, _ chinese: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ OR label == %@", english, chinese)).firstMatch
    }
    private func attach(_ name: String) {
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = name + " hierarchy"; tree.lifetime = .keepAlways; add(tree)
        let picture = XCTAttachment(screenshot: app.screenshot())
        picture.name = name; picture.lifetime = .keepAlways; add(picture)
    }
    private func withinWidth(_ element: XCUIElement, _ width: CGFloat, file: StaticString = #filePath, line: UInt = #line) {
        XCTAssertTrue(element.exists, file: file, line: line)
        let rect = element.frame
        XCTAssertGreaterThan(rect.width, 0, file: file, line: line)
        XCTAssertGreaterThanOrEqual(rect.minX, -1, file: file, line: line)
        XCTAssertLessThanOrEqual(rect.maxX, width + 1, file: file, line: line)
    }
    func testCompleteAppCompactHandoffPanelAt375() {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
        app = XCUIApplication(bundleIdentifier: "org.readmd.mobile")
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 30))
        let sidebar = named("Sidebar", "侧栏")
        XCTAssertTrue(sidebar.waitForExistence(timeout: 30))
        let width = app.frame.width
        XCTAssertEqual(width, 375, accuracy: 1, "Dedicated iPhone 13 mini must exercise a 375-point viewport")
        print("READMD_FULL_APP_VIEWPORT width=\(width) height=\(app.frame.height)")
        attach("compact-app-started-375")
        sidebar.tap()
        let interact = named("Interact", "互动")
        XCTAssertTrue(interact.waitForExistence(timeout: 10))
        interact.tap()
        let handoff = named("Device handoff", "设备接力")
        XCTAssertTrue(handoff.waitForExistence(timeout: 20), "Entry is revealed only after the real kernel info probe passes")
        withinWidth(handoff, width)
        XCTAssertGreaterThanOrEqual(handoff.frame.height, 43.5)
        attach("compact-app-interaction-sidebar-375")
        handoff.tap()
        let close = named("Close handoff", "关闭接力")
        XCTAssertTrue(close.waitForExistence(timeout: 10))
        let refresh = named("Refresh", "刷新")
        XCTAssertTrue(refresh.waitForExistence(timeout: 10))
        withinWidth(close, width); withinWidth(refresh, width)
        XCTAssertGreaterThanOrEqual(close.frame.height, 43.5)
        XCTAssertGreaterThanOrEqual(close.frame.width, 43.5)
        XCTAssertGreaterThanOrEqual(refresh.frame.height, 43.5)
        XCTAssertLessThanOrEqual(refresh.frame.maxY, app.frame.maxY + 1)
        let send = named("Send copy", "发送副本")
        XCTAssertTrue(send.exists); withinWidth(send, width)
        XCTAssertTrue(send.isHittable)
        XCTAssertGreaterThanOrEqual(send.frame.height, 43.5)
        let join = app.descendants(matching: .any).matching(NSPredicate(format: "label BEGINSWITH %@ OR label BEGINSWITH %@", "Join handoff", "加入接力")).firstMatch
        XCTAssertTrue(join.exists); withinWidth(join, width)
        XCTAssertTrue(join.isHittable)
        XCTAssertGreaterThanOrEqual(join.frame.height, 43.5)
        XCTAssertFalse(named("History", "接力记录").exists)
        XCTAssertFalse(named("Choose handoff", "选择接力").exists)
        XCTAssertFalse(named("Choose a handoff, send a copy, or join another.", "选择记录继续接力，或发送、加入新接力。").exists)
        XCTAssertFalse(named("Closing or stopping keeps existing drafts.", "关闭或停止不会删除草稿。").exists)
        XCTAssertTrue(named("Review history stays here. Returns are review drafts; originals stay unchanged.", "审阅记录留本机；回传仅待审，不覆盖原件。").exists)
        let span = refresh.frame.maxY - close.frame.minY
        XCTAssertLessThan(span, 500, "The initial panel should not fill the phone with empty-history controls and repeated explanations")
        print("READMD_COMPACT_PANEL_CONTROL_SPAN points=\(span)")
        attach("compact-app-handoff-panel-375")
        // Actual status refresh, without create/join/confirm/receive/return.
        refresh.tap()
        XCTAssertTrue(close.exists)
        close.tap()
        let gone = NSPredicate(format: "exists == false")
        expectation(for: gone, evaluatedWith: close)
        waitForExpectations(timeout: 10)
        attach("compact-app-handoff-closed-375")
        XCTAssertEqual(app.state, .runningForeground)
    }
}
