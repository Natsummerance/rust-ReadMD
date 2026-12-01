import XCTest

/// Exercises an installed complete ReadMD App with UI input only. No fixture
/// host, injected JavaScript, API calls or synthesized document-picker delegate.
final class FullAppHTMLExportUITests: XCTestCase {
    private var app: XCUIApplication!
    private let source = "# Full App HTML\n\nReadMD full app HTML verification.\n\n![Offline pixel](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jA1cAAAAASUVORK5CYII=)\n"

    private func named(_ english: String, _ chinese: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ OR label == %@", english, chinese)).firstMatch
    }
    private func attach(_ stage: String) {
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = stage + " hierarchy"; tree.lifetime = .keepAlways; add(tree)
        let picture = XCTAttachment(screenshot: app.screenshot())
        picture.name = stage; picture.lifetime = .keepAlways; add(picture)
    }
    private func ownFilesFolder() {
        for _ in 0..<6 {
            if app.navigationBars["ReadMD"].exists || app.buttons["ReadMD, Actions Menu"].exists { return }
            let own = app.cells.containing(.staticText, identifier: "ReadMD").firstMatch
            if own.exists { own.tap(); continue }
            let ownLabel = app.staticTexts["ReadMD"].firstMatch
            if ownLabel.exists && ownLabel.isHittable { ownLabel.tap(); continue }
            let onPhone = app.cells.containing(.staticText, identifier: "On My iPhone").firstMatch
            if onPhone.exists { onPhone.tap(); continue }
            let onPhoneLabel = app.staticTexts["On My iPhone"].firstMatch
            if onPhoneLabel.exists && onPhoneLabel.isHittable { onPhoneLabel.tap(); continue }
            let browse = app.buttons["Browse"].firstMatch
            if browse.exists { browse.tap(); continue }
            let locations = app.buttons["Locations"].firstMatch
            if locations.exists { locations.tap(); continue }
            break
        }
        attach("full-app-html-files-location")
        XCTAssertTrue(app.navigationBars["ReadMD"].exists || app.buttons["ReadMD, Actions Menu"].exists,
                      "Save only into this run's complete ReadMD App container")
    }

    func testCompleteAppHTMLExportThroughFilesPreservesDraft() {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
        app = XCUIApplication(bundleIdentifier: "org.readmd.mobile")
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 30))
        XCTAssertEqual(app.frame.width, 375, accuracy: 1)
        let create = named("New Document", "新建文档")
        XCTAssertTrue(create.waitForExistence(timeout: 20)); create.tap()
        let editor = app.textViews.matching(NSPredicate(format: "label BEGINSWITH %@ OR label BEGINSWITH %@", "Edit", "编辑")).firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 15), "The real CodeMirror editor must be accessible for native text input")
        editor.tap(); editor.typeText(source)
        XCTAssertTrue((editor.value as? String)?.contains("ReadMD full app HTML verification.") == true)
        attach("full-app-html-original-draft")
        let sidebar = named("Sidebar", "侧栏")
        XCTAssertTrue(sidebar.exists); sidebar.tap()
        let exportEntry = named("Export", "导出")
        XCTAssertTrue(exportEntry.waitForExistence(timeout: 10)); exportEntry.tap()
        let html = named("HTML", "HTML")
        XCTAssertTrue(html.waitForExistence(timeout: 15)); html.tap()
        attach("full-app-html-export-panel")
        let run = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ OR label == %@", "Export", "导出")).allElementsBoundByIndex.first { $0.isHittable }
        XCTAssertNotNil(run); run?.tap()
        let save = app.buttons["Save"].firstMatch
        XCTAssertTrue(save.waitForExistence(timeout: 40), "The real frozen HTML artifact must reach the native Files picker")
        attach("full-app-html-system-picker")
        ownFilesFolder(); save.tap()
        let success = app.descendants(matching: .any).matching(NSPredicate(format: "(label CONTAINS %@ AND label CONTAINS %@) OR (label CONTAINS %@ AND label CONTAINS %@)", "Export succeeded", "Recovery draft kept", "导出", "草稿")).firstMatch
        XCTAssertTrue(success.waitForExistence(timeout: 20))
        let pickerGone = NSPredicate(format: "exists == false")
        expectation(for: pickerGone, evaluatedWith: save); waitForExpectations(timeout: 20)
        attach("full-app-html-saved-result")
        let close = app.buttons.matching(NSPredicate(format: "label == %@ OR label == %@", "Close", "关闭")).allElementsBoundByIndex.first { $0.isHittable }
        if let close { close.tap() }
        XCTAssertTrue(editor.waitForExistence(timeout: 10))
        XCTAssertTrue((editor.value as? String)?.contains("ReadMD full app HTML verification.") == true,
                      "Exporting a copy must retain the unsaved editor draft")
        attach("full-app-html-draft-retained")
        XCTAssertEqual(app.state, .runningForeground)
        // A saved copy is not a saved original. Restart the complete App and
        // exercise its real durable-session/recovery path, without injection.
        app.terminate(); app.launch()
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 30))
        XCTAssertTrue(editor.waitForExistence(timeout: 30), "The unsaved draft should reopen through durable session recovery")
        let recovered = editor.value as? String ?? ""
        XCTAssertTrue(recovered.contains("ReadMD full app HTML verification."))
        XCTAssertTrue(recovered.contains("data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jA1cAAAAASUVORK5CYII="))
        attach("full-app-html-draft-recovered-after-restart")
        XCTAssertEqual(app.state, .runningForeground)
    }
}
