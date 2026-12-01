import Foundation
import UniformTypeIdentifiers

/// Keep the selected file's security scope alive while Rust reads and saves it.
final class DocumentAccess {
    static let extensions = ["md", "markdown", "mdown", "mkd", "mdx", "txt"]
    static var types: [UTType] { extensions.compactMap { UTType(filenameExtension: $0) } }

    private struct Scope {
        let url: URL
        var references: Int
    }
    private var scopes: [URL: Scope] = [:]
    private let bookmarkKey = "ReadMD.selectedDocuments"

    private func resolve(_ record: Data) -> (url: URL, stale: Bool)? {
        var stale = false
        guard let url = try? URL(resolvingBookmarkData: record, options: [.withoutUI, .withoutImplicitStartAccessing],
                                 relativeTo: nil, bookmarkDataIsStale: &stale) else { return nil }
        return (url, stale)
    }

    /// Resolve only the requested document; history must not consume active scopes.
    func retain(_ path: String) throws -> String {
        guard path.hasPrefix("/") else { throw CocoaError(.fileReadNoPermission) }
        let key = URL(fileURLWithPath: path).standardizedFileURL
        if scopes[key] != nil { return try open(key, remember: false) }
        if isInSandbox(key) { return key.path }
        let records = UserDefaults.standard.array(forKey: bookmarkKey) as? [Data] ?? []
        for record in records {
            guard let resolved = resolve(record), resolved.url.standardizedFileURL == key else { continue }
            return try open(resolved.url, remember: resolved.stale)
        }
        throw CocoaError(.fileReadNoPermission)
    }

    private func isInSandbox(_ url: URL) -> Bool {
        let sandbox = URL(fileURLWithPath: NSHomeDirectory()).resolvingSymlinksInPath().path + "/"
        return url.resolvingSymlinksInPath().path.hasPrefix(sandbox)
    }

    func open(_ url: URL, remember: Bool = true) throws -> String {
        guard url.isFileURL, Self.extensions.contains(url.pathExtension.lowercased()) else {
            throw CocoaError(.fileReadUnsupportedScheme)
        }
        let key = url.standardizedFileURL
        if var scope = scopes[key] {
            scope.references += 1
            scopes[key] = scope
            return key.path
        }
        let acquired = url.startAccessingSecurityScopedResource()
        guard acquired || isInSandbox(key) else {
            throw CocoaError(.fileReadNoPermission)
        }
        if acquired {
            scopes[key] = Scope(url: url, references: 1)
            if remember, let record = try? url.bookmarkData(options: .minimalBookmark, includingResourceValuesForKeys: nil,
                                                             relativeTo: nil) {
                var records = UserDefaults.standard.array(forKey: bookmarkKey) as? [Data] ?? []
                records.removeAll { $0 == record || resolve($0)?.url.standardizedFileURL == key }
                records.append(record)
                // Keep every currently open document, plus bounded recent history.
                let active = records.filter { resolve($0).map { scopes[$0.url.standardizedFileURL] != nil } ?? false }
                let recent = records.filter { resolve($0).map { scopes[$0.url.standardizedFileURL] == nil } ?? true }
                UserDefaults.standard.set(active + Array(recent.suffix(64)), forKey: bookmarkKey)
            }
        }
        return key.path
    }

    func release(_ path: String) {
        let key = URL(fileURLWithPath: path).standardizedFileURL
        guard var scope = scopes[key] else { return }
        scope.references -= 1
        if scope.references == 0 {
            scopes.removeValue(forKey: key)
            scope.url.stopAccessingSecurityScopedResource()
        } else { scopes[key] = scope }
    }

    deinit { for scope in scopes.values { scope.url.stopAccessingSecurityScopedResource() } }
}
