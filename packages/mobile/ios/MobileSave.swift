import Foundation
import CryptoKit

/// A bounded temporary snapshot for exporting a document copy through Files.
final class MobileSave {
    private let directory: URL
    let file: URL
    private let expected: Int
    private var written = 0
    private var nextChunk = 0
    private var handle: FileHandle?
    private var transferDigest = SHA256()
    private var sealedDigest: Data?
    private(set) var ready = false
    static let limit = 32 * 1024 * 1024

    init(name: String, size: Int) throws {
        let allowed = ["md", "markdown", "mdown", "mkd", "mdx", "txt", "pdf", "html", "htm", "epub", "zip", "docx", "pptx"]
        guard size >= 0, size <= Self.limit, !name.isEmpty, name.count <= 180,
              !name.hasPrefix("."), !name.contains("/"), !name.contains("\\"),
              !name.unicodeScalars.contains(where: { CharacterSet.controlCharacters.contains($0) }),
              allowed.contains((name as NSString).pathExtension.lowercased()) else {
            throw CocoaError(.fileWriteInvalidFileName)
        }
        expected = size
        directory = FileManager.default.temporaryDirectory.appendingPathComponent("ReadMD-Export-" + UUID().uuidString, isDirectory: true)
        file = directory.appendingPathComponent(name)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
        do {
            guard FileManager.default.createFile(atPath: file.path, contents: nil) else { throw CocoaError(.fileWriteUnknown) }
            handle = try FileHandle(forWritingTo: file)
        } catch {
            try? FileManager.default.removeItem(at: directory)
            throw error
        }
    }

    func append(index: Int, base64: String) throws {
        guard !ready, let handle, index == nextChunk, base64.utf8.count <= 43692,
              let data = Data(base64Encoded: base64), !data.isEmpty, data.count <= 32768,
              written + data.count <= expected else { throw CocoaError(.fileWriteUnknown) }
        try handle.write(contentsOf: data)
        transferDigest.update(data: data)
        written += data.count
        nextChunk += 1
    }

    func seal(chunks: Int) throws {
        guard !ready, chunks == nextChunk, written == expected, let handle else { throw CocoaError(.fileWriteUnknown) }
        try handle.synchronize()
        try handle.close()
        self.handle = nil
        sealedDigest = Data(transferDigest.finalize())
        ready = true
    }

    func verify(_ destination: URL) throws {
        guard ready, let sealedDigest else { throw CocoaError(.fileReadUnknown) }
        let acquired = destination.startAccessingSecurityScopedResource()
        defer { if acquired { destination.stopAccessingSecurityScopedResource() } }
        var failure: NSError?
        var match = false
        NSFileCoordinator().coordinate(readingItemAt: destination, options: [], error: &failure) { actual in
            do { match = try Self.digest(actual, expected: expected) == sealedDigest } catch { match = false }
        }
        guard failure == nil, match else { throw CocoaError(.fileReadUnknown) }
    }

    var mimeType: String {
        switch file.pathExtension.lowercased() {
        case "epub": return "application/epub+zip"
        case "zip": return "application/zip"
        case "docx": return "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        case "pptx": return "application/vnd.openxmlformats-officedocument.presentationml.presentation"
        case "pdf": return "application/pdf"
        case "html", "htm": return "text/html"
        case "txt": return "text/plain"
        default: return "text/markdown"
        }
    }

    private static func digest(_ url: URL, expected: Int) throws -> Data {
        let input = try FileHandle(forReadingFrom: url)
        defer { try? input.close() }
        var hash = SHA256()
        var total = 0
        while let data = try input.read(upToCount: 32768), !data.isEmpty {
            total += data.count
            guard total <= limit, total <= expected else { throw CocoaError(.fileReadTooLarge) }
            hash.update(data: data)
        }
        guard total == expected else { throw CocoaError(.fileReadUnknown) }
        return Data(hash.finalize())
    }

    func cleanup() {
        try? handle?.close()
        handle = nil
        try? FileManager.default.removeItem(at: directory)
    }
    deinit { cleanup() }
}
