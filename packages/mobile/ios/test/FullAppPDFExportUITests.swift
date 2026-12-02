import XCTest

/// ONE method per fresh owned simulator. The complete, externally frozen App
/// performs rendering and UIDocumentPicker publication. No injected JavaScript,
/// substituted bridge/delegate, model request or product modification is used.
final class FullAppPDFExportUITests: XCTestCase {
    private var app: XCUIApplication!
    private let stem = "ReadMD-PDF-QA"
    private let insertion = "LOCAL DRAFT KEPT. "
    private let afterRestart = "AFTER RESTART. "
    private let pending = "PENDING FIXTURE.\n\n"
    private var source = ""
    private var expected = ""
    private var trailingAXLineBreak = false

    private var editor: XCUIElement {
        app.textViews.matching(NSPredicate(format: "label BEGINSWITH %@ OR label BEGINSWITH %@", "Edit", "编辑")).firstMatch
    }
    private func named(_ english: String, _ chinese: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ OR label == %@", english, chinese)).firstMatch
    }
    private func waitTouchable(_ value: XCUIElement) {
        let ready = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in value.exists && value.isHittable }, object: nil)
        XCTAssertEqual(XCTWaiter.wait(for: [ready], timeout: 10), .completed)
    }
    private func attach(_ stage: String) {
        let tree = XCTAttachment(string: app.debugDescription)
        tree.name = stage + " hierarchy"; tree.lifetime = .keepAlways; add(tree)
        let picture = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        picture.name = stage; picture.lifetime = .keepAlways; add(picture)
    }
    private func body() -> String {
        var value = (editor.value as? String ?? "").replacingOccurrences(of: "\r\n", with: "\n")
        if trailingAXLineBreak && value.hasSuffix("\n") { value.removeLast() }
        return value
    }
    override func setUpWithError() throws {
        continueAfterFailure = false
        let encoded = ProcessInfo.processInfo.environment["READMD_PDF_QA_SOURCE_BASE64"] ?? ""
        let data = try XCTUnwrap(Data(base64Encoded: encoded))
        source = try XCTUnwrap(String(data: data, encoding: .utf8))
        XCTAssertTrue(source.contains("中文导出核验") && source.contains("data:image/png;base64,") && source.contains("\\frac"))
        XCTAssertLessThan(data.count, 32768)
        expected = source
        XCUIDevice.shared.orientation = .portrait
        app = XCUIApplication(bundleIdentifier: "org.readmd.mobile")
        app.launchArguments = ["-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 30))
        XCTAssertEqual(app.frame.width, 375, accuracy: 1)
    }
    private func reveal(_ english: String, _ chinese: String) {
        let tab = named(english, chinese)
        if !tab.exists || !tab.isHittable { named("Sidebar", "侧栏").tap() }
        waitTouchable(tab)
        // The current sidebar tabs toggle the panel when selected twice.
        if !tab.isSelected { tab.tap() }
    }
    private func checkActualFontsStatus() {
        reveal("Settings", "设置")
        let plugins = named("Plugins", "插件工坊")
        waitTouchable(plugins); plugins.tap()
        let installed = named("Chinese publication fonts · Installed", "中文出版字体 · 已安装")
        XCTAssertTrue(installed.waitForExistence(timeout: 25),
                      "The real App capability status must validate/probe the preseeded locked fonts; fixture material alone is not readiness")
        attach("pdf-actual-capability-fonts-status")
        let close = app.buttons.matching(NSPredicate(format: "label == %@ OR label == %@", "Close", "关闭")).allElementsBoundByIndex.first { $0.isHittable }
        XCTAssertNotNil(close); close?.tap()
    }
    private func ownFolder() {
        let located = { self.app.navigationBars["ReadMD"].exists || self.app.buttons["ReadMD, Actions Menu"].exists }
        if located() { return }
        // Observed native Files AX: DOC.browsingModeTabBar / Browse. Never
        // match a free-standing StaticText: WebKit can expose the welcome
        // heading behind the system sheet as hittable (first failure retained).
        let browse = app.tabBars["DOC.browsingModeTabBar"].buttons["Browse"].firstMatch
        if browse.exists && browse.isHittable && !browse.isSelected { browse.tap() }
        let phone = app.cells.containing(.staticText, identifier: "On My iPhone").firstMatch
        if phone.waitForExistence(timeout: 3) && phone.isHittable { phone.tap() }
        let folder = app.cells.containing(.staticText, identifier: "ReadMD").firstMatch
        let exists = folder.waitForExistence(timeout: 10)
        attach("pdf-files-native-browse-location")
        XCTAssertTrue(exists && folder.isHittable, "The real Browse location must expose the owned ReadMD folder; do not substitute an API or private path")
        folder.tap()
        let arrived = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in located() }, object: nil)
        XCTAssertEqual(XCTWaiter.wait(for: [arrived], timeout: 10), .completed)
        attach("pdf-files-location")
        XCTAssertTrue(located(), "Read/write only this new test App's own Documents folder")
    }
    private func openSynthetic(pendingReview: Bool = false) {
        checkActualFontsStatus()
        let welcome = named("Open Markdown", "打开文件")
        if welcome.exists && welcome.isHittable { welcome.tap() }
        else { reveal("Files", "文件"); let open = named("Open (Ctrl+O)", "打开文件 (Ctrl+O)"); waitTouchable(open); open.tap() }
        let navigation = app.navigationBars["FullDocumentManagerViewControllerNavigationBar"]
        XCTAssertTrue(navigation.waitForExistence(timeout: 20))
        ownFolder()
        let cell = app.cells.matching(identifier: stem + ", md").firstMatch
        XCTAssertTrue(cell.waitForExistence(timeout: 10))
        let thumbnail = cell.images.firstMatch
        if thumbnail.exists { thumbnail.tap() } else { cell.tap() }
        let open = app.buttons["Open"].firstMatch
        if open.waitForExistence(timeout: 2) && open.isHittable { open.tap() }
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: navigation)], timeout: 15), .completed)
        if !editor.waitForExistence(timeout: 2) { let edit = named("Edit (Ctrl+E)", "编辑 (Ctrl+E)"); waitTouchable(edit); edit.tap() }
        XCTAssertTrue(editor.waitForExistence(timeout: 15))
        expected = (pendingReview ? pending : "") + source
        trailingAXLineBreak = (editor.value as? String) == expected + "\n"
        XCTAssertEqual(body(), expected)
        if !pendingReview {
            editor.tap(); editor.typeText(insertion)
            let local = body()
            XCTAssertEqual(local.components(separatedBy: insertion).count, 2)
            XCTAssertEqual(local.replacingOccurrences(of: insertion, with: ""), source)
            expected = local
        }
        attach("pdf-exact-source-before-export")
    }
    private func beginExport() {
        reveal("Files", "文件")
        let entry = named("Export", "导出"); waitTouchable(entry); entry.tap()
        let pdf = named("PDF", "PDF"); waitTouchable(pdf); pdf.tap()
        attach("pdf-export-panel")
        let run = app.descendants(matching: .any).matching(NSPredicate(format: "label == %@ OR label == %@", "Export", "导出")).allElementsBoundByIndex.first { $0.isHittable }
        XCTAssertNotNil(run); run?.tap()
    }
    private func closeExport() {
        let close = app.buttons.matching(NSPredicate(format: "label == %@ OR label == %@", "Close", "关闭")).allElementsBoundByIndex.first { $0.isHittable }
        if let close { close.tap() }
        XCTAssertTrue(editor.waitForExistence(timeout: 15))
        XCTAssertEqual(body(), expected)
    }
    private func coldRestart(andEdit: Bool) {
        app.terminate(); app.launch()
        XCTAssertTrue(app.webViews.firstMatch.waitForExistence(timeout: 30))
        if !editor.waitForExistence(timeout: 3) { let edit = named("Edit (Ctrl+E)", "编辑 (Ctrl+E)"); waitTouchable(edit); edit.tap() }
        XCTAssertTrue(editor.waitForExistence(timeout: 20))
        XCTAssertEqual(body(), expected)
        if andEdit {
            editor.tap(); editor.typeText(afterRestart)
            let local = body()
            XCTAssertEqual(local.replacingOccurrences(of: afterRestart, with: ""), expected)
            expected = local
        }
        attach("pdf-source-after-cold-restart")
        // No cosmetic activate() after the data assertions: prior native QA
        // retained a first-failure caused by XCTest's extra idle barrier.
    }
    func testActualPDFSaveAndColdDraft() {
        openSynthetic(); beginExport()
        let save = app.buttons["Save"].firstMatch
        XCTAssertTrue(save.waitForExistence(timeout: 45), "Actual Rust artifact must reach the real Files picker")
        attach("pdf-system-save-picker"); ownFolder(); save.tap()
        let success = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@ AND label CONTAINS %@", "Export succeeded", "Recovery draft kept")).firstMatch
        XCTAssertTrue(success.waitForExistence(timeout: 20), "Success is valid only after native destination SHA readback")
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: save)], timeout: 15), .completed)
        attach("pdf-save-success"); closeExport(); coldRestart(andEdit: true)
    }
    func testActualPDFPickerCancellationKeepsDraft() {
        openSynthetic(); beginExport()
        let save = app.buttons["Save"].firstMatch
        XCTAssertTrue(save.waitForExistence(timeout: 45))
        let navigation = app.navigationBars["FullDocumentManagerViewControllerNavigationBar"]
        XCTAssertTrue(navigation.exists); attach("pdf-before-cancel"); navigation.swipeDown()
        XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "exists == false"), object: navigation)], timeout: 15), .completed)
        XCTAssertFalse(app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "Export succeeded")).firstMatch.exists)
        attach("pdf-after-cancel"); closeExport(); coldRestart(andEdit: false)
    }
    func testPendingReviewRefusesPDFAndKeepsProposal() {
        openSynthetic(pendingReview: true); beginExport()
        let refusal = named("Review the pending changes before exporting this format.", "请先审阅待处理修改，再导出此格式。")
        XCTAssertTrue(refusal.waitForExistence(timeout: 15), "A real retained proposal must block the mobile copy path")
        XCTAssertTrue(named("View changes", "查看修改").exists)
        XCTAssertFalse(app.buttons["Save"].firstMatch.exists)
        attach("pdf-pending-refusal")
        let cancel = named("Cancel", "取消"); waitTouchable(cancel); cancel.tap()
        closeExport(); coldRestart(andEdit: false)
    }
}
