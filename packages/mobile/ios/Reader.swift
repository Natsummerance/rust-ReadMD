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

final class Reader: UIViewController, WKNavigationDelegate, WKScriptMessageHandlerWithReply, UIDocumentPickerDelegate, WKDownloadDelegate {
    private var session: KernelSession?
    private var web: WKWebView!
    private let documents = DocumentAccess()
    private var reply: ((Any?, String?) -> Void)?
    private var incoming: [URL] = []
    private var loaded = false
    private var delivering = false
    private var downloads: [WKDownload: URL] = [:]
    private var pendingExports: [URL] = []
    private var exportPicker: UIDocumentPickerViewController?
    private var mobileSave: MobileSave?
    private var savePicker: UIDocumentPickerViewController?
    private var saveReply: ((Any?, String?) -> Void)?

    override func viewDidLoad() {
        super.viewDidLoad()
        view.backgroundColor = .systemBackground
        cleanAbandonedExports()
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
        config.userContentController.addScriptMessageHandler(self, contentWorld: .page, name: "readmdSaveDocument")
        let source = #"""
        window.ReadMDNativeSaveDocument = async (blob, name) => {
          const bridge = window.webkit.messageHandlers.readmdSaveDocument;
          let started = false;
          try {
            await bridge.postMessage({ action: 'begin', name, size: blob.size });
            started = true;
            let index = 0;
            for (let offset = 0; offset < blob.size; offset += 32768) {
              const bytes = new Uint8Array(await blob.slice(offset, offset + 32768).arrayBuffer());
              let text = '';
              for (const byte of bytes) text += String.fromCharCode(byte);
              await bridge.postMessage({ action: 'append', index: index++, data: btoa(text) });
            }
            const result = await bridge.postMessage({ action: 'finish', chunks: index });
            started = false;
            return result;
          } finally { if (started) await bridge.postMessage({ action: 'cancel' }).catch(() => {}); }
        };
        """#
        config.userContentController.addUserScript(WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true))
        web = WKWebView(frame: .zero, configuration: config)
        web.navigationDelegate = self
        web.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(web)
        let area = view.safeAreaLayoutGuide
        NSLayoutConstraint.activate([web.topAnchor.constraint(equalTo: area.topAnchor), web.bottomAnchor.constraint(equalTo: area.bottomAnchor),
                                     web.leadingAnchor.constraint(equalTo: area.leadingAnchor), web.trailingAnchor.constraint(equalTo: area.trailingAnchor)])
        web.load(URLRequest(url: session.url))
    }

    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        showNextExport()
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
        if action.shouldPerformDownload {
            guard action.sourceFrame.isMainFrame, let source = action.sourceFrame.request.url, isReader(source) else {
                decisionHandler(.cancel)
                return
            }
            decisionHandler(.download)
            return
        }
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
              ["readmdPickDocument", "readmdDocumentAccess", "readmdSaveDocument"].contains(message.name) else {
            replyHandler(nil, CocoaError(.fileReadNoPermission).localizedDescription)
            return
        }
        if message.name == "readmdSaveDocument" {
            handleSave(message.body, replyHandler: replyHandler)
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
                case "refresh_after_save":
                    guard request.count == 4, let documentID = request["document_id"] as? String,
                          let operationID = request["operation_id"] as? String else {
                        replyHandler(["refreshed": false, "reselect_required": true], nil)
                        return
                    }
                    let refreshed = documents.refreshBookmarkAfterSave(path: path, documentID: documentID, operationID: operationID) { document, operation, target in
                        document.withCString { id in operation.withCString { op in target.withCString { file in
                            readmd_kernel_verify_provider_save(id, op, file) == 1
                        } } }
                    }
                    // Bookmark maintenance cannot rewrite an already completed save receipt.
                    replyHandler(["refreshed": refreshed, "reselect_required": !refreshed], nil)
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
        if picker === exportPicker { finishExportPicker(); return }
        if picker === savePicker {
            savePicker = nil
            guard let selected = urls.first, let save = mobileSave else { finishMobileSave(nil, error: CocoaError(.fileReadUnknown)); return }
            DispatchQueue.global(qos: .userInitiated).async {
                let result = Result { try save.verify(selected) }
                DispatchQueue.main.async {
                    switch result {
                    case .success: self.finishMobileSave(["saved": true, "exportedCopy": true], error: nil)
                    case .failure(let error): self.finishMobileSave(nil, error: error)
                    }
                }
            }
            return
        }
        defer { reply = nil; showNextExport() }
        do { try reply?(urls.first.map { try documents.open($0) }, nil) }
        catch { reply?(nil, error.localizedDescription) }
    }

    func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) {
        if controller === exportPicker { finishExportPicker(); return }
        if controller === savePicker { savePicker = nil; finishMobileSave(["canceled": true], error: nil); return }
        reply?(nil, nil)
        reply = nil
        showNextExport()
    }

    private func handleSave(_ body: Any, replyHandler: @escaping (Any?, String?) -> Void) {
        guard let request = body as? [String: Any], let action = request["action"] as? String else {
            replyHandler(nil, CocoaError(.fileWriteUnknown).localizedDescription)
            return
        }
        if action == "begin" && mobileSave != nil {
            replyHandler(nil, CocoaError(.fileWriteUnknown).localizedDescription)
            return
        }
        do {
            switch action {
            case "begin":
                guard reply == nil, exportPicker == nil, savePicker == nil,
                      presentedViewController == nil, let name = request["name"] as? String,
                      let size = request["size"] as? Int else { throw CocoaError(.fileWriteUnknown) }
                mobileSave = try MobileSave(name: name, size: size)
                replyHandler(true, nil)
            case "append":
                guard let save = mobileSave, let index = request["index"] as? Int,
                      let data = request["data"] as? String else { throw CocoaError(.fileWriteUnknown) }
                try save.append(index: index, base64: data)
                replyHandler(true, nil)
            case "finish":
                guard let save = mobileSave, let chunks = request["chunks"] as? Int,
                      savePicker == nil, presentedViewController == nil else { throw CocoaError(.fileWriteUnknown) }
                try save.seal(chunks: chunks)
                saveReply = replyHandler
                let picker = UIDocumentPickerViewController(forExporting: [save.file], asCopy: true)
                savePicker = picker
                picker.delegate = self
                present(picker, animated: true)
            case "cancel":
                if savePicker == nil { mobileSave?.cleanup(); mobileSave = nil }
                replyHandler(true, nil)
            default: throw CocoaError(.fileWriteUnknown)
            }
        } catch {
            if savePicker == nil { mobileSave?.cleanup(); mobileSave = nil }
            replyHandler(nil, error.localizedDescription)
        }
    }

    private func finishMobileSave(_ result: [String: Bool]?, error: Error?) {
        mobileSave?.cleanup()
        mobileSave = nil
        saveReply?(result, error?.localizedDescription)
        saveReply = nil
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { self.showNextExport() }
    }

    func webView(_ webView: WKWebView, navigationAction: WKNavigationAction, didBecome download: WKDownload) {
        download.delegate = self
    }

    func download(_ download: WKDownload, decideDestinationUsing response: URLResponse, suggestedFilename: String,
                  completionHandler: @escaping (URL?) -> Void) {
        do {
            let directory = FileManager.default.temporaryDirectory.appendingPathComponent("ReadMD-Export-" + UUID().uuidString, isDirectory: true)
            try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
            let name = URL(fileURLWithPath: suggestedFilename).lastPathComponent
            let destination = directory.appendingPathComponent(name.isEmpty || name == "." || name == ".." ? "document.md" : name)
            downloads[download] = destination
            completionHandler(destination)
        } catch { completionHandler(nil); show(error) }
    }

    func downloadDidFinish(_ download: WKDownload) {
        guard let url = downloads.removeValue(forKey: download) else { return }
        pendingExports.append(url)
        showNextExport()
    }

    func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
        if let url = downloads.removeValue(forKey: download) { removeExport(url) }
        show(error)
    }

    private func showNextExport() {
        guard exportPicker == nil, savePicker == nil, mobileSave == nil, reply == nil, presentedViewController == nil, let url = pendingExports.first else { return }
        let picker = UIDocumentPickerViewController(forExporting: [url], asCopy: true)
        exportPicker = picker
        picker.delegate = self
        present(picker, animated: true)
    }

    private func finishExportPicker() {
        exportPicker = nil
        if !pendingExports.isEmpty { removeExport(pendingExports.removeFirst()) }
        // UIDocumentPicker dismisses asynchronously after its delegate callback.
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.3) { self.showNextExport() }
    }

    private func removeExport(_ url: URL) {
        try? FileManager.default.removeItem(at: url.deletingLastPathComponent())
    }

    private func cleanAbandonedExports() {
        let directory = FileManager.default.temporaryDirectory
        guard let entries = try? FileManager.default.contentsOfDirectory(at: directory, includingPropertiesForKeys: nil) else { return }
        for entry in entries {
            let name = entry.lastPathComponent
            guard name.hasPrefix("ReadMD-Export-"), UUID(uuidString: String(name.dropFirst("ReadMD-Export-".count))) != nil else { continue }
            try? FileManager.default.removeItem(at: entry)
        }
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
