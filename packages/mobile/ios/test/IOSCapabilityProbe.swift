import Foundation
import ReadMDKernel

/// Single-purpose native iOS executable. Run only on the owned simulator with
/// explicit new private profile/assets/output paths. All credentials originate
/// from this process's own embedded kernel and remain in memory. No full-App
/// credentials, WebView, bookmark, document or installation API is accessed.
@main
struct IOSCapabilityProbe {
    enum Failure: Error { case rejected(String) }
    static func main() {
        do { try run() }
        catch Failure.rejected(let code) { print("{\"ok\":false,\"probe_error\":\"\(code)\"}"); exit(1) }
        catch { print("{\"ok\":false,\"probe_error\":\"native_probe_failed\"}"); exit(1) }
    }
    static func run() throws {
        guard CommandLine.arguments.count == 4 else { throw Failure.rejected("explicit_profile_assets_output_required") }
        let profile = CommandLine.arguments[1], assets = CommandLine.arguments[2]
        let output = URL(fileURLWithPath: CommandLine.arguments[3])
        let owner = output.deletingLastPathComponent().appendingPathComponent(".owned-ios-capability-probe")
        guard [profile, assets, output.path].allSatisfy({ $0.hasPrefix("/") }),
              FileManager.default.fileExists(atPath: owner.path), !FileManager.default.fileExists(atPath: output.path) else {
            throw Failure.rejected("owned_new_probe_output_required")
        }
        let pointer = profile.withCString { data in assets.withCString { bundle in readmd_kernel_start_private(data, bundle) } }
        guard let pointer else { throw Failure.rejected("own_kernel_start_returned_nil") }
        let sessionData = Data(String(cString: pointer).utf8)
        readmd_kernel_free(pointer)
        defer { readmd_kernel_stop() }
        guard let session = try JSONSerialization.jsonObject(with: sessionData) as? [String: Any], session["ok"] as? Bool == true,
              let originText = session["url"] as? String, let origin = URL(string: originText), origin.host == "127.0.0.1",
              let password = session["password"] as? String else { throw Failure.rejected("own_kernel_session_invalid") }
        let auth = "Basic " + Data("readmd:\(password)".utf8).base64EncodedString()
        let configuration = URLSessionConfiguration.ephemeral
        configuration.connectionProxyDictionary = [:]
        configuration.timeoutIntervalForRequest = 12
        configuration.timeoutIntervalForResource = 15
        let queue = OperationQueue(); queue.maxConcurrentOperationCount = 1
        let client = URLSession(configuration: configuration, delegate: nil, delegateQueue: queue)
        defer { client.invalidateAndCancel() }
        func request(_ body: [String: Any]) throws -> [String: Any] {
            var request = URLRequest(url: origin.appendingPathComponent("api/capabilities/packs"))
            request.httpMethod = "POST"; request.httpBody = try JSONSerialization.data(withJSONObject: body)
            request.setValue("application/json", forHTTPHeaderField: "Content-Type")
            request.setValue(originText.trimmingCharacters(in: CharacterSet(charactersIn: "/")), forHTTPHeaderField: "Origin")
            request.setValue(auth, forHTTPHeaderField: "Authorization")
            let completed = DispatchSemaphore(value: 0)
            var received: Data?, response: HTTPURLResponse?, failed = false
            let task = client.dataTask(with: request) { data, headers, error in
                received = data; response = headers as? HTTPURLResponse; failed = error != nil; completed.signal()
            }
            task.resume()
            guard completed.wait(timeout: .now() + 18) == .success, !failed, let response, let received, received.count < 1024 * 1024 else {
                task.cancel(); throw Failure.rejected("own_api_request_failed")
            }
            var value = (try? JSONSerialization.jsonObject(with: received)) as? [String: Any]
            if value == nil { value = ["ok": false, "error_code": "non_json_http_response"] }
            value?["http_status"] = response.statusCode
            return value ?? [:]
        }
        let status = try request(["action": "status", "id": "fonts"])
        let catalog = try request(["action": "catalog"])
        let allowed = ["http_status", "ok", "id", "version", "platform", "installed", "ready", "busy", "busy_code", "present", "error_code", "legacy_migration_error", "cleanup_pending"]
        var safeStatus: [String: Any] = [:]
        for key in allowed { safeStatus[key] = status[key] }
        let fonts = (catalog["packs"] as? [[String: Any]] ?? []).filter { $0["id"] as? String == "fonts" }.map { entry -> [String: Any] in
            var safe: [String: Any] = [:]
            for key in ["id", "version", "platform", "available", "installedBytes"] { safe[key] = entry[key] }
            return safe
        }
        var safeCatalog: [String: Any] = ["fonts": fonts]
        for key in ["http_status", "ok", "error_code", "platform"] { safeCatalog[key] = catalog[key] }
        let result: [String: Any] = ["scope": "independent_ios_native_probe_not_full_app", "fonts_status": safeStatus,
            "catalog": safeCatalog, "own_session_credentials_only": true, "credentials_recorded": false,
            "installation_api_called": false, "full_app_accessed": false, "models_called": false]
        let data = try JSONSerialization.data(withJSONObject: result, options: [.sortedKeys, .prettyPrinted])
        try data.write(to: output, options: .withoutOverwriting)
        print(String(decoding: data, as: UTF8.self))
    }
}
