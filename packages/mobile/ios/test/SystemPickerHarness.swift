import UIKit
import WebKit
import CryptoKit

/// Test-only host. It compiles the unmodified Reader, DocumentAccess and
/// MobileSave and invokes their real main-frame JS bridge from a native button.
@main
final class SystemPickerHarnessApp: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let configuration = UISceneConfiguration(name: "Picker QA", sessionRole: session.role)
        configuration.delegateClass = SystemPickerHarnessScene.self
        return configuration
    }
}

final class SystemPickerHarnessScene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = SystemPickerHarness()
        self.window = window
        window.makeKeyAndVisible()
    }
}

final class SystemPickerHarness: UIViewController {
    private let reader = Reader()
    private let ready = UILabel()
    private let result = UILabel()
    private let inspection = UILabel()
    private var events: [[String: Any]] = []
    private var callbackCount = 0
    private let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    private let caseName = ProcessInfo.processInfo.environment["PICKER_QA_CASE"] ?? "unknown"
    private let uniqueName = "ReadMD-Chinese-CRLF.md"
    private let existingName = "Existing-safety.md"
    private let original = Data("# Existing sentinel\r\nDO NOT REPLACE WITHOUT CONFIRMATION\r\n".utf8)
    private let payloadA = Data([0xef, 0xbb, 0xbf]) + Data("# 中文保存\r\n第二行 café 🙂\r\n".utf8)
    private let payloadB = Data([0xff, 0xfe]) + Data("# 替换夹具\r\n".utf16.flatMap { [UInt8($0 & 255), UInt8($0 >> 8)] })

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        try! FileManager.default.createDirectory(at: documents, withIntermediateDirectories: true)
        for url in try! FileManager.default.contentsOfDirectory(at: documents, includingPropertiesForKeys: nil) {
            if url.lastPathComponent.hasPrefix("ReadMD-Chinese-CRLF") || url.lastPathComponent.hasPrefix("Existing-safety") || url.lastPathComponent.hasPrefix("ReadMD-Picker-Document") || url.lastPathComponent.hasPrefix("ReadMD-Picker-Article") { try! FileManager.default.removeItem(at: url) }
        }
        try! original.write(to: documents.appendingPathComponent(existingName))

        let controls = UIStackView()
        controls.axis = .vertical
        controls.spacing = 3
        controls.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(controls)
        ready.text = "loading"
        ready.accessibilityIdentifier = "bridgeReady"
        result.text = "no callback"
        result.accessibilityIdentifier = "saveResult"
        result.numberOfLines = 2
        result.font = .systemFont(ofSize: 10)
        inspection.text = "not inspected"
        inspection.accessibilityIdentifier = "inspectionResult"
        inspection.numberOfLines = 2
        inspection.font = .systemFont(ofSize: 8)
        controls.addArrangedSubview(ready)
        controls.addArrangedSubview(button("Save new fixture", "saveNew", #selector(saveNew)))
        controls.addArrangedSubview(button("Save existing fixture", "saveExisting", #selector(saveExisting)))
        controls.addArrangedSubview(button("Save PDF fixture", "savePDF", #selector(savePDF)))
        controls.addArrangedSubview(button("Save HTML fixture", "saveHTML", #selector(saveHTML)))
        controls.addArrangedSubview(button("Inspect fixture bytes", "inspect", #selector(inspect)))
        controls.addArrangedSubview(result)
        controls.addArrangedSubview(inspection)
        addChild(reader)
        reader.view.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(reader.view)
        reader.didMove(toParent: self)
        let area = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([
            controls.topAnchor.constraint(equalTo: area.topAnchor), controls.leadingAnchor.constraint(equalTo: area.leadingAnchor, constant: 8),
            controls.trailingAnchor.constraint(equalTo: area.trailingAnchor, constant: -8), controls.heightAnchor.constraint(equalToConstant: 240),
            reader.view.topAnchor.constraint(equalTo: controls.bottomAnchor), reader.view.leadingAnchor.constraint(equalTo: area.leadingAnchor),
            reader.view.trailingAnchor.constraint(equalTo: area.trailingAnchor), reader.view.bottomAnchor.constraint(equalTo: area.bottomAnchor)
        ])
        Timer.scheduledTimer(withTimeInterval: 0.3, repeats: true) { [weak self] timer in
            guard let self, let web = self.findWeb(self.reader.view), web.url?.path == "/", !web.isLoading else { return }
            web.evaluateJavaScript("typeof window.ReadMDNativeSaveDocument") { value, _ in
                if value as? String == "function" { self.ready.text = "ready"; timer.invalidate() }
            }
        }
        record(["event": "fixture_seeded", "original_base64": original.base64EncodedString(), "payload_a_base64": payloadA.base64EncodedString(), "payload_b_base64": payloadB.base64EncodedString()])
    }

    private func button(_ title: String, _ identifier: String, _ action: Selector) -> UIButton {
        let button = UIButton(type: .system)
        button.setTitle(title, for: .normal)
        button.accessibilityIdentifier = identifier
        button.addTarget(self, action: action, for: .touchUpInside)
        return button
    }
    private func findWeb(_ view: UIView) -> WKWebView? {
        if let web = view as? WKWebView { return web }
        for child in view.subviews { if let web = findWeb(child) { return web } }
        return nil
    }
    @objc private func saveNew() { save(name: uniqueName, data: payloadA) }
    @objc private func saveExisting() { save(name: existingName, data: payloadB) }
    @objc private func savePDF() { save(name: "ReadMD-Picker-Document.pdf", data: SystemPickerFixtures.pdf) }
    @objc private func saveHTML() { save(name: "ReadMD-Picker-Article.html", data: SystemPickerFixtures.html) }
    private func save(name: String, data: Data) {
        guard let web = findWeb(reader.view) else { result.text = "web missing"; return }
        result.text = "pending"
        record(["event": "save_started", "name": name, "base64": data.base64EncodedString()])
        let mime = name.hasSuffix(".pdf") ? "application/pdf" : name.hasSuffix(".html") ? "text/html;charset=utf-8" : "text/markdown"
        web.callAsyncJavaScript("""
            const bytes = Uint8Array.from(atob(payload), c => c.charCodeAt(0));
            return await window.ReadMDNativeSaveDocument(new Blob([bytes], { type: mime }), name);
            """, arguments: ["payload": data.base64EncodedString(), "name": name, "mime": mime], in: nil, in: .page) { [weak self] outcome in
            guard let self else { return }
            self.callbackCount += 1
            var event: [String: Any] = ["event": "save_callback", "count": self.callbackCount]
            switch outcome {
            case .success(let value): event["callback"] = value ?? NSNull()
            case .failure(let error): event["error"] = error.localizedDescription
            }
            self.result.text = self.json(event)
            self.record(event)
            self.inspect()
        }
    }
    @objc private func inspect() {
        var files: [[String: Any]] = []
        for url in (try? FileManager.default.contentsOfDirectory(at: documents, includingPropertiesForKeys: nil)) ?? [] {
            guard ["md", "pdf", "html", "htm"].contains(url.pathExtension.lowercased()), let bytes = try? Data(contentsOf: url) else { continue }
            files.append(["name": url.lastPathComponent, "base64": bytes.base64EncodedString(), "sha256": SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()])
        }
        files.sort { ($0["name"] as! String) < ($1["name"] as! String) }
        let temp = (try? FileManager.default.contentsOfDirectory(at: FileManager.default.temporaryDirectory, includingPropertiesForKeys: nil)) ?? []
        let report: [String: Any] = ["event": "inspection", "files": files, "callback_count": callbackCount,
                                  "temporary_exports": temp.filter { $0.lastPathComponent.hasPrefix("ReadMD-Export-") }.count]
        inspection.text = json(report)
        record(report)
    }
    private func json(_ value: [String: Any]) -> String {
        String(data: try! JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]), encoding: .utf8)!
    }
    private func record(_ event: [String: Any]) {
        events.append(event)
        let report: [String: Any] = ["case": caseName, "events": events, "documents": documents.path]
        let name = "qa-results-" + caseName.filter { $0.isLetter || $0.isNumber || $0 == "-" } + ".json"
        try! JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys]).write(to: documents.appendingPathComponent(name), options: .atomic)
    }
}
