import XCTest

final class SystemPickerUITests: XCTestCase {
    private var app: XCUIApplication!
    private let original = Data("# Existing sentinel\r\nDO NOT REPLACE WITHOUT CONFIRMATION\r\n".utf8)
    private let payloadA = Data([0xef, 0xbb, 0xbf]) + Data("# 中文保存\r\n第二行 café 🙂\r\n".utf8)
    private let payloadB = Data([0xff, 0xfe]) + Data("# 替换夹具\r\n".utf16.flatMap { [UInt8($0 & 255), UInt8($0 >> 8)] })

    override func setUpWithError() throws {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launchEnvironment["PICKER_QA_CASE"] = name.components(separatedBy: " ").last?.replacingOccurrences(of: "]", with: "") ?? "case"
        app.launch()
        XCTAssertTrue(app.staticTexts["bridgeReady"].waitForExistence(timeout: 30))
        let ready = NSPredicate(format: "label == %@", "ready")
        expectation(for: ready, evaluatedWith: app.staticTexts["bridgeReady"])
        waitForExpectations(timeout: 30)
    }

    private func attach(_ stage: String) {
        let hierarchy = XCTAttachment(string: app.debugDescription)
        hierarchy.name = stage + " hierarchy"
        hierarchy.lifetime = .keepAlways
        add(hierarchy)
        let screenshot = XCTAttachment(screenshot: app.screenshot())
        screenshot.name = stage
        screenshot.lifetime = .keepAlways
        add(screenshot)
    }
    private func open(_ button: String) {
        app.buttons[button].tap()
        XCTAssertTrue(app.buttons["Save"].firstMatch.waitForExistence(timeout: 20))
        attach("picker-open")
    }
    private func chooseOwnDocuments() {
        for _ in 0..<5 {
            if app.navigationBars["ReadMD Picker QA"].exists || app.buttons["ReadMD Picker QA, Actions Menu"].exists { return }
            let own = app.cells.containing(.staticText, identifier: "ReadMD Picker QA").firstMatch
            if own.exists { own.tap(); continue }
            let ownLabel = app.staticTexts["ReadMD Picker QA"].firstMatch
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
        attach("picker-location")
        XCTAssertTrue(app.navigationBars["ReadMD Picker QA"].exists || app.buttons["ReadMD Picker QA, Actions Menu"].exists, "Must export only into the test app's own Files folder")
    }
    private func waitCallback(_ fragment: String) {
        let predicate = NSPredicate(format: "label CONTAINS %@", fragment)
        expectation(for: predicate, evaluatedWith: app.staticTexts["saveResult"])
        waitForExpectations(timeout: 20)
        attach("callback")
    }
    private func inspect() -> [String: Any] {
        app.buttons["inspect"].tap()
        let value = app.staticTexts["inspectionResult"].label
        return try! JSONSerialization.jsonObject(with: Data(value.utf8)) as! [String: Any]
    }
    private func bytes(_ name: String, _ report: [String: Any]) -> Data? {
        let file = (report["files"] as! [[String: Any]]).first { $0["name"] as? String == name }
        return (file?["base64"] as? String).flatMap { Data(base64Encoded: $0) }
    }
    private func cancelPicker() {
        // iOS 27 exposes a stale "Cancel" accessibility overlay at the More
        // button's coordinates. Use the real sheet's standard dismissal gesture.
        let navigation = app.navigationBars["FullDocumentManagerViewControllerNavigationBar"]
        XCTAssertTrue(navigation.exists)
        navigation.swipeDown()
        waitCallback("\"canceled\":true")
    }

    func testSaveNewFileBytesAndVerifiedCallback() {
        open("saveNew")
        chooseOwnDocuments()
        app.buttons["Save"].firstMatch.tap()
        waitCallback("\"saved\":true")
        XCTAssertTrue(app.staticTexts["saveResult"].label.contains("\"exportedCopy\":true"))
        let report = inspect()
        XCTAssertEqual(bytes("ReadMD-Chinese-CRLF.md", report), payloadA)
        XCTAssertEqual(bytes("Existing-safety.md", report), original)
        XCTAssertEqual(report["callback_count"] as? Int, 1)
        XCTAssertEqual(report["temporary_exports"] as? Int, 0)
    }

    func testCancelPickerDoesNotWriteOrClaimSaved() {
        open("saveNew")
        cancelPicker()
        let report = inspect()
        XCTAssertNil(bytes("ReadMD-Chinese-CRLF.md", report))
        XCTAssertEqual(bytes("Existing-safety.md", report), original)
        XCTAssertEqual(report["callback_count"] as? Int, 1)
        XCTAssertEqual(report["temporary_exports"] as? Int, 0)
        XCTAssertFalse(app.staticTexts["saveResult"].label.contains("\"saved\":true"))
    }

    func testPDFBytesAndVerifiedExportCopyCallback() {
        open("savePDF")
        chooseOwnDocuments()
        app.buttons["Save"].firstMatch.tap()
        waitCallback("\"saved\":true")
        XCTAssertTrue(app.staticTexts["saveResult"].label.contains("\"exportedCopy\":true"))
        let report = inspect()
        XCTAssertEqual(bytes("ReadMD-Picker-Document.pdf", report), SystemPickerFixtures.pdf)
        XCTAssertEqual(bytes("Existing-safety.md", report), original)
        XCTAssertEqual(report["callback_count"] as? Int, 1)
        XCTAssertEqual(report["temporary_exports"] as? Int, 0)
    }

    func testHTMLBytesAndVerifiedExportCopyCallback() {
        open("saveHTML")
        chooseOwnDocuments()
        app.buttons["Save"].firstMatch.tap()
        waitCallback("\"saved\":true")
        XCTAssertTrue(app.staticTexts["saveResult"].label.contains("\"exportedCopy\":true"))
        let report = inspect()
        XCTAssertEqual(bytes("ReadMD-Picker-Article.html", report), SystemPickerFixtures.html)
        XCTAssertEqual(bytes("Existing-safety.md", report), original)
        XCTAssertEqual(report["callback_count"] as? Int, 1)
        XCTAssertEqual(report["temporary_exports"] as? Int, 0)
    }

    func testHTMLCancellationDoesNotWriteOrClaimSaved() {
        open("saveHTML")
        cancelPicker()
        let report = inspect()
        XCTAssertNil(bytes("ReadMD-Picker-Article.html", report))
        XCTAssertEqual(bytes("Existing-safety.md", report), original)
        XCTAssertEqual(report["callback_count"] as? Int, 1)
        XCTAssertEqual(report["temporary_exports"] as? Int, 0)
        XCTAssertFalse(app.staticTexts["saveResult"].label.contains("\"saved\":true"))
    }

    func testExistingFileIsNotSilentlyOverwrittenAndCanBeCancelled() {
        open("saveExisting")
        chooseOwnDocuments()
        app.buttons["Save"].firstMatch.tap()
        // The local File Provider's CFUserNotification belongs to SpringBoard,
        // so its buttons are absent from the presenting app's element tree.
        let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let stop = system.buttons["Stop"].firstMatch
        XCTAssertTrue(stop.waitForExistence(timeout: 10))
        attach("existing-file-system-confirmation")
        XCTAssertTrue(system.buttons["Replace"].firstMatch.exists)
        stop.tap()
        if app.buttons["Save"].firstMatch.waitForExistence(timeout: 3) { cancelPicker() }
        else { waitCallback("\"canceled\":true") }
        let report = inspect()
        XCTAssertEqual(bytes("Existing-safety.md", report), original)
        XCTAssertEqual((report["files"] as? [[String: Any]])?.count, 1)
        XCTAssertEqual(report["callback_count"] as? Int, 1)
        XCTAssertEqual(report["temporary_exports"] as? Int, 0)
        XCTAssertFalse(app.staticTexts["saveResult"].label.contains("\"saved\":true"))
    }
}
