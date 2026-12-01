import XCTest

/// Run ONE selected method per new dedicated simulator/container. Tests drive
/// the installed complete ReadMD candidate and the external fixture App only.
final class OriginalProviderUITests: XCTestCase {
    private var readmd: XCUIApplication!
    private var fixture: XCUIApplication!
    private var axTrailingLineBreak = false

    private func named(_ app: XCUIApplication, _ english: String, _ chinese: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ OR label == %@", english, chinese)).firstMatch
    }
    private var editor: XCUIElement {
        readmd.textViews.matching(NSPredicate(format: "label BEGINSWITH %@ OR label BEGINSWITH %@", "Edit", "编辑")).firstMatch
    }
    private func editorSource() -> String {
        var value = OriginalProviderFixtures.lf(editor.value as? String ?? "")
        if axTrailingLineBreak && value.hasSuffix("\n") { value.removeLast() }
        return value
    }
    private func activateReadMD() {
        readmd.activate()
        XCTAssertTrue(readmd.wait(for: .runningForeground, timeout: 5))
        let ready = NSPredicate { _, _ in self.named(self.readmd, "Sidebar", "侧栏").isHittable }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: ready, object: nil)], timeout: 5), .completed)
    }
    private func attach(_ app: XCUIApplication, _ stage: String) {
        guard app.state == .runningForeground else {
            attachText("App state: \(app.state.rawValue); no background accessibility snapshot requested", stage + " state")
            let picture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
            picture.name = stage; picture.lifetime = .keepAlways; add(picture)
            return
        }
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = stage + " hierarchy"; tree.lifetime = .keepAlways; add(tree)
        let picture = XCTAttachment(screenshot: app.screenshot())
        picture.name = stage; picture.lifetime = .keepAlways; add(picture)
    }
    private func attachText(_ value: String, _ name: String) {
        let attachment = XCTAttachment(string: value)
        attachment.name = name; attachment.lifetime = .keepAlways; add(attachment)
    }
    @discardableResult private func invokeFixture(_ identifier: String) -> [String: Any] {
        // activate() returned before the other App was touchable on iOS 27
        // (the first-failure hit point was {-1,-1}). Relaunching this test-only
        // App is safe: its launch path never resets or writes the original.
        fixture.launch()
        XCTAssertTrue(fixture.wait(for: .runningForeground, timeout: 5))
        let touchable = NSPredicate { _, _ in self.fixture.buttons[identifier].isHittable }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: touchable, object: nil)], timeout: 5), .completed)
        let report = fixture.staticTexts["originalFixtureInspection"]
        let old = report.label
        fixture.buttons[identifier].tap()
        let complete = NSPredicate { _, _ in
            let value = report.label
            return value != old && value.hasPrefix("{")
        }
        let result = XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: complete, object: nil)], timeout: 15)
        attachText(report.label, "external fixture byte report")
        XCTAssertEqual(result, .completed, "External fixture must finish actual coordinated I/O")
        let value = (try? JSONSerialization.jsonObject(with: Data(report.label.utf8))) as? [String: Any]
        XCTAssertEqual(value?["ok"] as? Bool, true, "External fixture I/O failure is not an accepted test result")
        return value ?? [:]
    }
    private func bytes(_ name: String, _ report: [String: Any]) -> Data? {
        let row = (report["files"] as? [[String: Any]])?.first { $0["name"] as? String == name }
        return (row?["base64"] as? String).flatMap { Data(base64Encoded: $0) }
    }
    private func assertSentinelAndNoSidecars(_ report: [String: Any]) {
        XCTAssertEqual(bytes(OriginalProviderFixtures.sentinelName, report), OriginalProviderFixtures.sentinel)
        XCTAssertEqual(report["directory_entries"] as? [String],
                       [OriginalProviderFixtures.documentName, OriginalProviderFixtures.sentinelName].sorted(),
                       "No temporary sidecar or alternate saved copy may remain in the external folder")
    }

    override func setUpWithError() throws {
        continueAfterFailure = false
        XCUIDevice.shared.orientation = .portrait
        fixture = XCUIApplication(bundleIdentifier: OriginalProviderFixtures.fixtureBundle)
        fixture.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        fixture.launchEnvironment["ORIGINAL_QA_CASE"] = name
        fixture.launch()
        XCTAssertTrue(fixture.buttons["resetOriginalFixtures"].waitForExistence(timeout: 20))
        readmd = XCUIApplication(bundleIdentifier: "org.readmd.mobile")
        readmd.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        readmd.launch()
        XCTAssertTrue(readmd.webViews.firstMatch.waitForExistence(timeout: 30))
        XCTAssertEqual(readmd.frame.width, 375, accuracy: 1)
        XCTAssertTrue(named(readmd, "Open Markdown", "打开文件").waitForExistence(timeout: 20),
                      "Use a fresh ReadMD container per case; do not discard another case's retained draft")
        let seeded = invokeFixture("resetOriginalFixtures")
        XCTAssertEqual(bytes(OriginalProviderFixtures.documentName, seeded), OriginalProviderFixtures.initialBytes)
        assertSentinelAndNoSidecars(seeded)
        activateReadMD()
        attach(readmd, "original-case-fresh-complete-app")
    }
    override func tearDownWithError() throws {
        // Capture the failure/success state before any owner later archives and
        // deletes this simulator. Never reset files or clear drafts here.
        let final = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        final.name = "original-case-final-screen"; final.lifetime = .keepAlways; add(final)
        if let readmd { attachText("ReadMD state: \(readmd.state.rawValue)", "original-case-final-readmd-state") }
        if let fixture, fixture.state != .notRunning {
            fixture.launch()
            if fixture.wait(for: .runningForeground, timeout: 3) && fixture.buttons["inspectOriginalFixtures"].isHittable {
                fixture.buttons["inspectOriginalFixtures"].tap()
                let ready = NSPredicate { _, _ in fixture.staticTexts["originalFixtureInspection"].label.hasPrefix("{") }
                _ = XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: ready, object: nil)], timeout: 10)
                attach(fixture, "original-case-final-external-state")
                attachText(fixture.staticTexts["originalFixtureInspection"].label, "final external fixture report")
            }
        }
    }

    private func waitUntilHittable(_ element: XCUIElement, _ description: String) {
        let ready = NSPredicate { _, _ in element.exists && element.isHittable }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: ready, object: nil)], timeout: 10),
                       .completed, description)
    }
    private func revealFileActions() {
        let files = named(readmd, "Files", "文件")
        if !files.exists || !files.isHittable { named(readmd, "Sidebar", "侧栏").tap() }
        waitUntilHittable(files, "The real Files tab must be touchable")
        attach(readmd, "original-sidebar-before-files-selection")
        // Files is a toggle, not an idempotent destination. Clicking the
        // already-selected default tab closes the panel on the phone.
        if !files.isSelected { files.tap() }
        let open = named(readmd, "Open (Ctrl+O)", "打开文件 (Ctrl+O)")
        waitUntilHittable(open, "The Files panel must expose a touchable Open action")
        XCTAssertTrue(files.isSelected)
        attach(readmd, "original-files-actions-ready")
    }
    private func dismissSystemPicker(_ stage: String) {
        let navigation = readmd.navigationBars["FullDocumentManagerViewControllerNavigationBar"]
        XCTAssertTrue(navigation.waitForExistence(timeout: 20))
        attach(readmd, stage + " before dismissal")
        navigation.swipeDown()
        let gone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: navigation)
        XCTAssertEqual(XCTWaiter.wait(for: [gone], timeout: 15), .completed,
                       "An editor behind the picker does not prove that the system sheet was canceled")
        attach(readmd, stage + " after dismissal")
    }
    private func beginPicker() {
        activateReadMD()
        let welcomeOpen = named(readmd, "Open Markdown", "打开文件")
        if welcomeOpen.exists && welcomeOpen.isHittable { welcomeOpen.tap() }
        else {
            revealFileActions()
            named(readmd, "Open (Ctrl+O)", "打开文件 (Ctrl+O)").tap()
        }
        XCTAssertTrue(readmd.navigationBars["FullDocumentManagerViewControllerNavigationBar"].waitForExistence(timeout: 20))
        attach(readmd, "original-real-files-picker")
    }
    private func selectExternalOriginal() {
        beginPicker()
        for _ in 0..<7 {
            if readmd.navigationBars[OriginalProviderFixtures.fixtureFolder].exists ||
                readmd.buttons[OriginalProviderFixtures.fixtureFolder + ", Actions Menu"].exists { break }
            let folder = readmd.cells.containing(.staticText, identifier: OriginalProviderFixtures.fixtureFolder).firstMatch
            if folder.exists { folder.tap(); continue }
            let folderLabel = readmd.staticTexts[OriginalProviderFixtures.fixtureFolder].firstMatch
            if folderLabel.exists && folderLabel.isHittable { folderLabel.tap(); continue }
            let phone = readmd.cells.containing(.staticText, identifier: "On My iPhone").firstMatch
            if phone.exists { phone.tap(); continue }
            let phoneLabel = readmd.staticTexts["On My iPhone"].firstMatch
            if phoneLabel.exists && phoneLabel.isHittable { phoneLabel.tap(); continue }
            let browse = readmd.buttons["Browse"].firstMatch
            if browse.exists { browse.tap(); continue }
            let locations = readmd.buttons["Locations"].firstMatch
            if locations.exists { locations.tap(); continue }
            break
        }
        let document = readmd.staticTexts.matching(NSPredicate(format: "label == %@ OR label == %@",
            OriginalProviderFixtures.documentStem, OriginalProviderFixtures.documentName)).firstMatch
        XCTAssertTrue(document.waitForExistence(timeout: 10), "Only select the owned original in the other App's folder")
        attach(readmd, "original-external-folder-selected")
        // In iOS 27 the grid title is a separate text subview: tapping it did
        // not select the document. Target the observed cell's actual thumbnail.
        let cell = readmd.cells.matching(identifier: OriginalProviderFixtures.documentStem + ", md").firstMatch
        XCTAssertTrue(cell.exists); cell.images.firstMatch.tap()
        let open = readmd.buttons["Open"].firstMatch
        if open.waitForExistence(timeout: 2) && open.isHittable { open.tap() }
        let pickerGone = XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"),
            object: readmd.navigationBars["FullDocumentManagerViewControllerNavigationBar"])
        XCTAssertEqual(XCTWaiter.wait(for: [pickerGone], timeout: 10), .completed, "The real Files selection must finish before editing")
        let edit = named(readmd, "Edit (Ctrl+E)", "编辑 (Ctrl+E)")
        XCTAssertTrue(edit.waitForExistence(timeout: 20)); XCTAssertTrue(edit.isEnabled); edit.tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 15))
        let actual = OriginalProviderFixtures.lf(editor.value as? String ?? "")
        let expected = OriginalProviderFixtures.lf(OriginalProviderFixtures.initialText)
        // WebKit AX exposes one terminal contenteditable line break that is
        // absent from the real review source (independently checked in the
        // retained first-open database). Do not normalize disk-byte assertions.
        axTrailingLineBreak = actual == expected + "\n"
        XCTAssertEqual(editorSource(), expected)
        attach(readmd, "original-opened-in-real-editor")
    }
    private func makeLocalEdit() -> String {
        editor.tap(); editor.typeText(OriginalProviderFixtures.insertion)
        let local = editorSource()
        XCTAssertEqual(local.components(separatedBy: OriginalProviderFixtures.insertion).count, 2)
        XCTAssertEqual(local.replacingOccurrences(of: OriginalProviderFixtures.insertion, with: ""),
                       OriginalProviderFixtures.lf(OriginalProviderFixtures.initialText), "Native edit must not silently lose original Unicode")
        attachText(local, "exact local draft before save")
        return local
    }

    func testExternalOriginalBOMCRLFSaveAndReopen() {
        selectExternalOriginal(); let local = makeLocalEdit()
        named(readmd, "Save", "保存").tap()
        let saved = named(readmd, "Saved", "已保存").waitForExistence(timeout: 20)
        attach(readmd, "original-save-result-before-independent-readback")
        let report = invokeFixture("inspectOriginalFixtures")
        XCTAssertEqual(bytes(OriginalProviderFixtures.documentName, report), OriginalProviderFixtures.requiredBytes(forVisibleEditor: local),
                       "The external original itself must match UTF-8 BOM and CRLF; a sandbox copy is not a pass")
        assertSentinelAndNoSidecars(report)
        XCTAssertTrue(saved, "Byte publication without a verified success receipt is still not a completed save")
        readmd.terminate(); readmd.launch()
        XCTAssertTrue(readmd.webViews.firstMatch.waitForExistence(timeout: 30))
        if !editor.waitForExistence(timeout: 3) {
            let edit = named(readmd, "Edit (Ctrl+E)", "编辑 (Ctrl+E)")
            XCTAssertTrue(edit.waitForExistence(timeout: 15)); XCTAssertTrue(edit.isEnabled); edit.tap()
        }
        XCTAssertTrue(editor.waitForExistence(timeout: 15))
        XCTAssertEqual(editorSource(), local)
        attach(readmd, "original-closed-app-and-reopened")
        waitUntilHittable(editor, "The reopened original must accept a real edit")
        let reopenedMarker = "\nEDIT AFTER REOPEN.\n"
        editor.tap(); editor.typeText(reopenedMarker)
        let reopenedDraft = editorSource()
        XCTAssertEqual(reopenedDraft.components(separatedBy: reopenedMarker).count, 2)
        XCTAssertEqual(reopenedDraft.replacingOccurrences(of: reopenedMarker, with: ""), local)
        attachText(reopenedDraft, "exact draft after reopening and editing original")
        attach(readmd, "original-reopened-and-edited-draft-kept")
        // A new edit is still a draft. Merely typing after reopen must not
        // publish another original write or silently change its byte format.
        let afterEdit = invokeFixture("inspectOriginalFixtures")
        XCTAssertEqual(bytes(OriginalProviderFixtures.documentName, afterEdit),
                       OriginalProviderFixtures.requiredBytes(forVisibleEditor: local))
        assertSentinelAndNoSidecars(afterEdit)
        // All App editing and independent byte assertions are complete. A
        // cosmetic reactivation with the software keyboard open can wait for
        // a missing XCTest animation notification; capture the App before the
        // readback instead of adding that unrelated end-of-test barrier.
    }

    func testExternalChangeConflictsAndKeepsLocalDraft() {
        selectExternalOriginal(); let local = makeLocalEdit()
        let external = invokeFixture("mutateOriginalFixture")
        XCTAssertEqual(bytes(OriginalProviderFixtures.documentName, external), OriginalProviderFixtures.externalBytes)
        activateReadMD(); named(readmd, "Save", "保存").tap()
        // A clear toast can report a safe conflict; no specific dialog is
        // required. Retain its exact visible text before the toast expires.
        let conflict = readmd.descendants(matching: .any).matching(NSPredicate(format:
            "label CONTAINS[c] %@ OR label CONTAINS[c] %@ OR label CONTAINS %@ OR label CONTAINS %@",
            "file changed outside ReadMD", "file changed externally", "文件已在 ReadMD 外更改", "文件已被其他程序修改")).firstMatch
        XCTAssertTrue(conflict.waitForExistence(timeout: 20))
        attachText(conflict.label, "actual visible conflict message")
        XCTAssertFalse(conflict.label.contains("{error}"), "A visible interpolation placeholder is not an accepted conflict message")
        attach(readmd, "original-conflict-no-overwrite")
        // Never click the editor's own Cancel action while dismissing a
        // possible native alert: that action could discard the retained draft.
        let alertCancel = readmd.alerts.buttons.matching(NSPredicate(format: "label == %@ OR label == %@", "Cancel", "取消")).firstMatch
        if alertCancel.exists && alertCancel.isHittable { alertCancel.tap() }
        XCTAssertTrue(editor.waitForExistence(timeout: 10))
        XCTAssertEqual(editorSource(), local)
        XCTAssertFalse(named(readmd, "Saved", "已保存").exists)
        waitUntilHittable(editor, "The draft must remain editable after a refused original save")
        XCTAssertTrue(editor.isEnabled)
        let continuedMarker = "\nEDIT AFTER CONFLICT.\n"
        editor.tap(); editor.typeText(continuedMarker)
        let continued = editorSource()
        XCTAssertEqual(continued.components(separatedBy: continuedMarker).count, 2)
        XCTAssertEqual(continued.replacingOccurrences(of: continuedMarker, with: ""), local)
        attachText(continued, "exact draft after continuing to edit conflict")
        revealFileActions()
        let saveAs = named(readmd, "Save As", "另存为")
        waitUntilHittable(saveAs, "Save As must remain available after the original save is refused")
        XCTAssertTrue(saveAs.isEnabled); saveAs.tap()
        // Open and cancel the real export picker; do not publish another
        // original write or treat an enabled button alone as a successful path.
        dismissSystemPicker("original-conflict-save-as-canceled")
        XCTAssertEqual(editorSource(), continued)
        let report = invokeFixture("inspectOriginalFixtures")
        XCTAssertEqual(bytes(OriginalProviderFixtures.documentName, report), OriginalProviderFixtures.externalBytes)
        assertSentinelAndNoSidecars(report)
        activateReadMD(); attach(readmd, "original-conflict-local-draft-retained")
    }

    func testCancelOpenPickerKeepsUnsavedDraftAndOriginal() {
        named(readmd, "New Document", "新建文档").tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 15)); editor.tap(); editor.typeText(OriginalProviderFixtures.canceledDraft)
        let local = editor.value as? String ?? ""; attachText(local, "unsaved draft before picker cancel")
        beginPicker()
        // The system sheet is really dismissed; no fake delegate/callback.
        dismissSystemPicker("original-open-picker-cancel")
        XCTAssertTrue(editor.waitForExistence(timeout: 15))
        XCTAssertEqual(editor.value as? String, local)
        let report = invokeFixture("inspectOriginalFixtures")
        XCTAssertEqual(bytes(OriginalProviderFixtures.documentName, report), OriginalProviderFixtures.initialBytes)
        assertSentinelAndNoSidecars(report)
        activateReadMD(); attach(readmd, "original-open-canceled-draft-retained")
    }
}
