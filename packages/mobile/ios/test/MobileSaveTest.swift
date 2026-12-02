import Foundation

@main
struct MobileSaveTest {
    static func main() throws {
        let destination = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(UUID().uuidString + ".md")
        defer { try? FileManager.default.removeItem(at: destination) }
        let content = Data("# 中文测试\r\n".utf8)
        let save = try MobileSave(name: "文档.md", size: content.count)
        precondition(save.mimeType == "text/markdown")
        do { try save.append(index: 1, base64: content.base64EncodedString()); fatalError("out of order accepted") } catch {}
        try save.append(index: 0, base64: content.base64EncodedString())
        try save.seal(chunks: 1)
        try content.write(to: destination)
        try save.verify(destination)
        try Data("different".utf8).write(to: destination)
        do { try save.verify(destination); fatalError("mismatch accepted") } catch {}
        let temporary = save.file
        save.cleanup()
        precondition(!FileManager.default.fileExists(atPath: temporary.path))
        do { _ = try MobileSave(name: "../escape.md", size: 0); fatalError("unsafe name accepted") } catch {}
        do { _ = try MobileSave(name: "large.md", size: MobileSave.limit + 1); fatalError("oversize accepted") } catch {}
        let incomplete = try MobileSave(name: "incomplete.md", size: 2)
        try incomplete.append(index: 0, base64: Data([1]).base64EncodedString())
        do { try incomplete.seal(chunks: 1); fatalError("incomplete accepted") } catch {}
        let abandoned = incomplete.file
        incomplete.cleanup()
        precondition(!FileManager.default.fileExists(atPath: abandoned.path))
        let empty = try MobileSave(name: "empty.md", size: 0)
        try empty.seal(chunks: 0)
        try Data().write(to: destination)
        try empty.verify(destination)
        empty.cleanup()
        let html = Data("<!doctype html><p>中文</p>".utf8)
        let htmlSave = try MobileSave(name: "报告.HTML", size: html.count)
        precondition(htmlSave.mimeType == "text/html")
        try htmlSave.append(index: 0, base64: html.base64EncodedString())
        try htmlSave.seal(chunks: 1)
        try html.write(to: destination)
        try htmlSave.verify(destination)
        htmlSave.cleanup()
        // Storage/readback uses binary bytes without parsing an EPUB on the
        // picker thread. The kernel tests validate the real writer's OCF book.
        var epub = Data([0x50, 0x4b, 3, 4]); epub.append(Data("application/epub+zip".utf8))
        epub.append(Data(repeating: 0x9a, count: 70_000))
        try verifyEpub(epub, destination: destination)
        if CommandLine.arguments.count > 1 {
            try verifyEpub(Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])), destination: destination)
        }
        print("MobileSave: existing order/payload/cleanup and EPUB MIME/chunking/sealed digest/readback passed (host; no device claim)")
    }

    private static func verifyEpub(_ epub: Data, destination: URL) throws {
        let save = try MobileSave(name: "冻结书籍.EPUB", size: epub.count)
        defer { save.cleanup() }
        precondition(save.mimeType == "application/epub+zip")
        var chunks = 0
        for offset in stride(from: 0, to: epub.count, by: 32_768) {
            try save.append(index: chunks, base64: epub.subdata(in: offset..<min(epub.count, offset + 32_768)).base64EncodedString())
            chunks += 1
        }
        try save.seal(chunks: chunks)
        try epub.write(to: destination)
        try save.verify(destination)
        var changed = epub; changed[changed.count / 2] ^= 1
        try changed.write(to: destination)
        do { try save.verify(destination); fatalError("same-length EPUB corruption accepted") } catch {}
        try epub.dropLast().write(to: destination)
        do { try save.verify(destination); fatalError("truncated EPUB accepted") } catch {}
        var oversized = epub; oversized.append(0)
        try oversized.write(to: destination)
        do { try save.verify(destination); fatalError("oversized EPUB accepted") } catch {}
        // A post-seal change to both files must not redefine the expected hash.
        try changed.write(to: save.file); try changed.write(to: destination)
        do { try save.verify(destination); fatalError("mutated source and EPUB target accepted") } catch {}
        save.cleanup()
        precondition(!FileManager.default.fileExists(atPath: save.file.path))
    }
}
