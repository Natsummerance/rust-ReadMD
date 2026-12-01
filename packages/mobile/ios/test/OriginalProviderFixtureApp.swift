import UIKit
import CryptoKit

/// Owns only synthetic external originals. No ReadMD code, kernel, bridge,
/// credentials, bookmarks or test hooks are linked into this App.
@main
final class OriginalProviderFixtureApp: UIResponder, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: "Original QA", sessionRole: session.role)
        config.delegateClass = OriginalProviderFixtureScene.self
        return config
    }
}

final class OriginalProviderFixtureScene: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = OriginalProviderFixtureController()
        self.window = window; window.makeKeyAndVisible()
    }
}

final class OriginalProviderFixtureController: UIViewController {
    private let result = UILabel()
    private var serial = 0
    private var events: [[String: Any]] = []
    private let work = DispatchQueue(label: "org.readmd.originalqa.files")
    private let documents = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
    private let caseName = ProcessInfo.processInfo.environment["ORIGINAL_QA_CASE"] ?? "unassigned"

    override func viewDidLoad() {
        super.viewDidLoad(); view.backgroundColor = .systemBackground
        let stack = UIStackView(); stack.axis = .vertical; stack.spacing = 12
        stack.translatesAutoresizingMaskIntoConstraints = false; view.addSubview(stack)
        let title = UILabel(); title.text = "Owned external-original fixtures"; stack.addArrangedSubview(title)
        for (title, identifier, action) in [
            ("Reset owned fixtures", "resetOriginalFixtures", #selector(reset)),
            ("Change original from this App", "mutateOriginalFixture", #selector(mutate)),
            ("Read original bytes", "inspectOriginalFixtures", #selector(inspect))
        ] {
            let button = UIButton(type: .system); button.setTitle(title, for: .normal)
            button.accessibilityIdentifier = identifier; button.addTarget(self, action: action, for: .touchUpInside)
            button.heightAnchor.constraint(greaterThanOrEqualToConstant: 44).isActive = true
            stack.addArrangedSubview(button)
        }
        result.text = "unseeded"; result.accessibilityIdentifier = "originalFixtureInspection"
        result.font = .monospacedSystemFont(ofSize: 10, weight: .regular); result.numberOfLines = 12
        stack.addArrangedSubview(result)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.leadingAnchor, constant: 12),
            stack.trailingAnchor.constraint(equalTo: view.safeAreaLayoutGuide.trailingAnchor, constant: -12),
            stack.topAnchor.constraint(equalTo: view.safeAreaLayoutGuide.topAnchor, constant: 12)
        ])
        // Deliberately do not reset on launch. A relaunch must never erase a
        // successful save, a failed publication or evidence of an external edit.
    }

    @objc private func reset() {
        perform("reset") {
            try FileManager.default.createDirectory(at: self.documents, withIntermediateDirectories: true)
            try self.coordinatedWrite(OriginalProviderFixtures.initialBytes, name: OriginalProviderFixtures.documentName)
            try self.coordinatedWrite(OriginalProviderFixtures.sentinel, name: OriginalProviderFixtures.sentinelName)
        }
    }
    @objc private func mutate() {
        perform("external_coordinated_write") {
            try self.coordinatedWrite(OriginalProviderFixtures.externalBytes, name: OriginalProviderFixtures.documentName)
        }
    }
    @objc private func inspect() { perform("inspect") {} }

    private func coordinatedWrite(_ bytes: Data, name: String) throws {
        let url = documents.appendingPathComponent(name)
        var coordinationError: NSError?; var outcome: Result<Void, Error>?
        // Same-document content updates use empty options, including an atomic
        // temporary-file rename. This is a real other-App write, not an injected
        // ReadMD failure or a simulated UIDocumentPicker callback.
        NSFileCoordinator().coordinate(writingItemAt: url, options: [], error: &coordinationError) { actual in
            outcome = Result { try bytes.write(to: actual, options: .atomic) }
        }
        if let coordinationError { throw coordinationError }
        guard let outcome else { throw CocoaError(.fileWriteUnknown) }
        try outcome.get()
    }
    private func coordinatedRead(_ name: String) throws -> Data {
        var coordinationError: NSError?; var outcome: Result<Data, Error>?
        NSFileCoordinator().coordinate(readingItemAt: documents.appendingPathComponent(name), options: [], error: &coordinationError) { actual in
            outcome = Result { try Data(contentsOf: actual) }
        }
        if let coordinationError { throw coordinationError }
        guard let outcome else { throw CocoaError(.fileReadUnknown) }
        return try outcome.get()
    }
    private func perform(_ action: String, mutation: @escaping () throws -> Void) {
        serial += 1; let number = serial; result.text = "busy \(number)"
        work.async {
            var event: [String: Any] = ["case": self.caseName, "inspection": number, "action": action]
            do {
                try mutation()
                var files: [[String: Any]] = []
                for name in [OriginalProviderFixtures.documentName, OriginalProviderFixtures.sentinelName] {
                    let bytes = try self.coordinatedRead(name)
                    files.append(["name": name, "bytes": bytes.count, "base64": bytes.base64EncodedString(),
                                  "sha256": SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined()])
                }
                event["ok"] = true; event["files"] = files
                event["directory_entries"] = try FileManager.default.contentsOfDirectory(atPath: self.documents.path).sorted()
            } catch {
                event["ok"] = false; event["native_error_domain"] = (error as NSError).domain
                event["native_error_code"] = (error as NSError).code
            }
            DispatchQueue.main.async {
                self.events.append(event)
                self.result.text = String(data: try! JSONSerialization.data(withJSONObject: event, options: [.sortedKeys]), encoding: .utf8)
                let cache = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("OriginalProviderQA")
                try! FileManager.default.createDirectory(at: cache, withIntermediateDirectories: true)
                let record: [String: Any] = ["case": self.caseName, "events": self.events]
                let leaf = self.caseName.filter { $0.isLetter || $0.isNumber || $0 == "-" }
                try! JSONSerialization.data(withJSONObject: record, options: [.prettyPrinted, .sortedKeys])
                    .write(to: cache.appendingPathComponent("fixture-records-\(leaf).json"), options: .atomic)
            }
        }
    }
}
