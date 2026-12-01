import UIKit
import WebKit
import ReadMDKernel

private struct KernelSession: Decodable {
    let url: URL
    let password: String

    static func start() throws -> Self {
        let files = FileManager.default
        let data = try files.url(for: .applicationSupportDirectory, in: .userDomainMask, appropriateFor: nil, create: true)
        let assets = Bundle.main.bundleURL.appendingPathComponent("assets")
        guard let ptr = readmd_kernel_start_private(data.path, assets.path) else { throw CocoaError(.executableLoad) }
        defer { readmd_kernel_free(ptr) }
        return try JSONDecoder().decode(Self.self, from: Data(String(cString: ptr).utf8))
    }
}

final class Reader: UIViewController, WKNavigationDelegate, WKScriptMessageHandlerWithReply, UIDocumentPickerDelegate {
    private var session: KernelSession?
    private var web: WKWebView!
    private let documents = DocumentAccess()
    private var reply: ((Any?, String?) -> Void)?
    private var incoming: [URL] = []
    private var loaded = false
    private var delivering = false

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        do {
            session = try KernelSession.start()
        } catch {
            let message = UILabel()
            message.text = error.localizedDescription
            message.numberOfLines = 0
            view.addSubview(message)
            message.frame = view.bounds.insetBy(dx: 24, dy: 24)
            message.autoresizingMask = [.flexibleWidth, .flexibleHeight]
            return
        }
        guard let session else { return }
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "readmdPickDocument")
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "readmdDocumentAccess")
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(web)
        let area = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([web.topAnchor.constraint(equalTo: area.topAnchor), web.bottomAnchor.constraint(equalTo: area.bottomAnchor),
                                     web.leadingAnchor.constraint(equalTo: area.leadingAnchor), web.trailingAnchor.constraint(equalTo: area.trailingAnchor)])
        web.load(URLRequest(url: session.url))
    }

    func webView(_ webView: WKWebView, didReceive challenge: URLAuthenticationChallenge,
                 completionHandler: @escaping (URLSession.AuthChallengeDisposition, URLCredential?) -> Void) {
        let space = challenge.protectionSpace
        guard let session, space.host == session.url.host, space.port == session.url.port, space.protocol == "http",
              space.realm == "ReadMD Mobile", !space.isProxy(), space.authenticationMethod == NSURLAuthenticationMethodHTTPBasic,
              challenge.previousFailureCount == 0 else {
            completionHandler(.cancelAuthenticationChallenge, nil)
            return
        }
        completionHandler(.useCredential, URLCredential(user: "readmd", password: session.password, persistence: .forSession))
    }

    func webView(_ webView: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler: @escaping (WKNavigationActionPolicy) -> Void) {
        guard let target = action.targetFrame else { decisionHandler(.cancel); return }
        // Keep the privileged main document on the reader route, including on redirects.
        if target.isMainFrame {
            guard let url = action.request.url, isReader(url) else { decisionHandler(.cancel); return }
        }
        decisionHandler(.allow)
    }

    private func isReader(_ url: URL) -> Bool {
        guard let origin = session?.url else { return false }
        return url.scheme == origin.scheme && url.host == origin.host && url.port == origin.port && url.path == "/"
    }

    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage,
                               replyHandler: @escaping (Any?, String?) -> Void) {
        guard message.frameInfo.isMainFrame, let caller = message.frameInfo.request.url, isReader(caller),
              ["readmdPickDocument", "readmdDocumentAccess"].contains(message.name) else {
            replyHandler(nil, CocoaError(.fileReadNoPermission).localizedDescription)
            return
        }
        if message.name == "readmdDocumentAccess" {
            guard let request = message.body as? [String: Any], let path = request["path"] as? String else {
                replyHandler(nil, CocoaError(.fileReadNoPermission).localizedDescription)
                return
            }
            do {
                switch request["action"] as? String {
                case "retain": replyHandler(try documents.retain(path), nil)
                case "release": documents.release(path); replyHandler(nil, nil)
                default: replyHandler(nil, CocoaError(.fileReadNoPermission).localizedDescription)
                }
            } catch { replyHandler(nil, error.localizedDescription) }
            return
        }
        guard reply == nil, presentedViewController == nil else { replyHandler(nil, nil); return }
        reply = replyHandler
        let picker = UIDocumentPickerViewController(forOpeningContentTypes: DocumentAccess.types, asCopy: false)
        picker.delegate = self
        present(picker, animated: true)
    }

    func documentPicker(_ picker: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
        defer { reply = nil }
        do { try reply?(urls.first.map { try documents.open($0) }, nil) }
        catch { reply?(nil, error.localizedDescription) }
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        reply?(nil, nil)
        reply = nil
    }

    func receive(_ urls: [URL]) {
        incoming.append(contentsOf: urls)
        deliverNext()
    }

    func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        loaded = true
        deliverNext()
    }

    private func deliverNext() {
        guard loaded, !delivering, !incoming.isEmpty else { return }
        let url = incoming.removeFirst()
        do {
            let path = try documents.open(url)
            delivering = true
            web.callAsyncJavaScript("await window.__readmdSessionReady; await openDocumentPath(path, {browserCopy:false});",
                                    arguments: ["path": path], in: nil, in: .page) { [weak self] result in
                guard let self else { return }
                self.documents.release(path)
                self.delivering = false
                if case .failure(let error) = result { self.show(error) }
                self.deliverNext()
            }
        } catch {
            show(error)
            deliverNext()
        }
    }

    private func show(_ error: Error) {
        let message = UIAlertController(title: nil, message: error.localizedDescription, preferredStyle: .alert)
        message.addAction(UIAlertAction(title: NSLocalizedString("OK", comment: ""), style: .default))
        present(message, animated: true)
    }
}
