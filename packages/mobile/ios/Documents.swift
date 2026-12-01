import Foundation
import UniformTypeIdentifiers

/// Keep the selected file's security scope alive while Rust reads and saves it.
final class DocumentAccess {
    static let extensions = ["md", "markdown", "mdown", "mkd", "mdx", "txt"]
    static var types: [UTType] { extensions.compactMap { UTType(filenameExtension: $0) } }

    struct Resources {
        var start: (URL) -> Bool
        var stop: (URL) -> Void
        var bookmark: (URL) throws -> Data
        var resolve: (Data) throws -> (url: URL, stale: Bool)
        static let system = Self(start: { $0.startAccessingSecurityScopedResource() }, stop: { $0.stopAccessingSecurityScopedResource() },
            bookmark: { try $0.bookmarkData(options: .minimalBookmark, includingResourceValuesForKeys: nil, relativeTo: nil) },
            resolve: { record in
                var stale = false
                let url = try URL(resolvingBookmarkData: record, options: [.withoutUI, .withoutImplicitStartAccessing],
                                  relativeTo: nil, bookmarkDataIsStale: &stale)
                return (url, stale)
            })
    }
    struct Bookmarks {
        var load: () -> [Data]
        var save: ([Data]) throws -> Void
        static let standard = Self(load: { UserDefaults.standard.array(forKey: "ReadMD.selectedDocuments") as? [Data] ?? [] },
                                   save: { UserDefaults.standard.set($0, forKey: "ReadMD.selectedDocuments") })
    }

    private struct Scope {
        let url: URL
        var references: Int
    }
    private var scopes: [URL: Scope] = [:]
    private let resources: Resources
    private let bookmarks: Bookmarks

    init(resources: Resources = .system, bookmarks: Bookmarks = .standard) {
        self.resources = resources; self.bookmarks = bookmarks
    }

    private func resolve(_ record: Data) -> (url: URL, stale: Bool)? {
        do {
            let (url, stale) = try resources.resolve(record)
            return (url, stale)
        } catch {
            return nil
        }
    }

    /// Resolve only the requested document; history must not consume active scopes.
    func retain(_ path: String) throws -> String {
        guard path.hasPrefix("/") else { throw CocoaError(.fileReadNoPermission) }
        let key = URL(fileURLWithPath: path).standardizedFileURL
        if scopes[key] != nil { return try open(key, remember: false) }
        if isInSandbox(key) { return key.path }
        let records = bookmarks.load()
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
        let acquired = resources.start(url)
        guard acquired || isInSandbox(key) else {
            throw CocoaError(.fileReadNoPermission)
        }
        if acquired {
            scopes[key] = Scope(url: url, references: 1)
            if remember { do {
                let record = try resources.bookmark(url)
                var records = bookmarks.load()
                records.removeAll { $0 == record || resolve($0)?.url.standardizedFileURL == key }
                records.append(record)
                // Keep every currently open document, plus bounded recent history.
                let active = records.filter { resolve($0).map { scopes[$0.url.standardizedFileURL] != nil } ?? false }
                let recent = records.filter { resolve($0).map { scopes[$0.url.standardizedFileURL] == nil } ?? true }
                try bookmarks.save(active + Array(recent.suffix(64)))
            } catch {
            } }
        }
        return key.path
    }

    /// The verifier reads the current kernel journal. A page-provided JSON receipt is not a proof.
    /// This never starts a scope: the exact URL originally retained by the picker/bookmark owns access.
    func refreshBookmarkAfterSave(path: String, documentID: String, operationID: String,
                                  verify: (String, String, String) -> Bool) -> Bool {
        guard path.hasPrefix("/"), path.utf8.count <= 32768, !path.utf8.contains(0),
              !documentID.isEmpty, documentID.utf8.count <= 128, !documentID.utf8.contains(0),
              !operationID.isEmpty, operationID.utf8.count <= 128, !operationID.utf8.contains(0) else { return false }
        let key = URL(fileURLWithPath: path).standardizedFileURL
        guard key.path == path, let scope = scopes[key], scope.references > 0,
              scope.url.standardizedFileURL == key, verify(documentID, operationID, path) else { return false }
        var prior: [Data]?
        do {
            let record = try resources.bookmark(scope.url)
            let check = try resources.resolve(record)
            guard !check.stale, check.url.standardizedFileURL == key else { return false }
            let old = bookmarks.load()
            // Keep the old bytes as fallback; never delete a broken original bookmark on an uncertain write.
            let updated = [record] + old.filter { $0 != record }
            guard updated.count <= 256, updated.reduce(0, { $0 + $1.count }) <= 1024 * 1024 else { return false }
            prior = old
            try bookmarks.save(updated)
            guard bookmarks.load() == updated else { throw CocoaError(.fileWriteUnknown) }
            return true
        } catch {
            if let prior { try? bookmarks.save(prior) }
            return false
        }
    }

    func release(_ path: String) {
        let key = URL(fileURLWithPath: path).standardizedFileURL
        guard var scope = scopes[key] else { return }
        scope.references -= 1
        if scope.references == 0 {
            scopes.removeValue(forKey: key)
            resources.stop(scope.url)
        } else { scopes[key] = scope }
    }

    deinit { for scope in scopes.values { resources.stop(scope.url) } }
}
