import Foundation

@main
struct MobileSaveTest {
    static func main() throws {
        let destination = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(UUID().uuidString + ".md")
        defer { try? FileManager.default.removeItem(at: destination) }
        if let mode = CommandLine.arguments.dropFirst().first, ["--docx-storage-only", "--docx-readback"].contains(mode) {
            let bytes = CommandLine.arguments.count > 2
                ? try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[2])) : zipPayload()
            let readback = mode == "--docx-readback"
            try verifyZip(bytes, destination: destination, readback: readback, name: "冻结文档.DOCX",
                          mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document")
            print(readback ? "MobileSave DOCX: MIME, sealed bytes, coordinated target readback and corruption rejection passed (host; no device claim)"
                           : "MobileSave DOCX storage-only: MIME/chunks/seal/cleanup passed; coordinated target readback NOT tested")
            return
        }
        // This separate host mode exercises transfer/storage when a restricted
        // runner denies NSFileCoordinator. It does not certify target readback.
        if CommandLine.arguments.dropFirst().first == "--zip-storage-only" {
            let zip = CommandLine.arguments.count > 2
                ? try Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[2])) : zipPayload()
            try verifyZip(zip, destination: destination, readback: false)
            print("MobileSave ZIP storage-only: MIME/name/order/chunks/seal/cleanup passed; coordinated target readback NOT tested")
            return
        }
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
        try verifyZip(zipPayload(), destination: destination)
        try verifyZip(zipPayload(), destination: destination, name: "冻结文档.DOCX",
                      mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document")
        if CommandLine.arguments.count > 2 {
            try verifyZip(Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[2])), destination: destination)
        }
        print("MobileSave: existing order/payload/cleanup and EPUB/ZIP/DOCX MIME/chunking/sealed digest/readback passed (host; no device claim)")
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

    private static func zipPayload() -> Data {
        // Opaque binary transfer fixture, not a ZIP structure validator. The
        // optional artifact argument exercises a real kernel-generated ZIP.
        var bytes = Data([0x50, 0x4b, 3, 4])
        bytes.append(Data("\u{feff}# 中文\r\n![图](images/红 图.png)\r\n".utf8))
        bytes.append(Data(repeating: 0x9a, count: 70_000))
        return bytes
    }

    private static func verifyZip(_ zip: Data, destination: URL, readback: Bool = true,
                                  name: String = "Markdown和图片.ZIP", mime: String = "application/zip") throws {
        precondition(!zip.isEmpty)
        for name in ["../escape.zip", "a/b.zip", "a\\b.ZIP", ".hidden.zip", "file:///copy.zip", "copy.zip.exe", "copy.zip\u{0}"] {
            do { _ = try MobileSave(name: name, size: zip.count); fatalError("unsafe ZIP name accepted") } catch {}
        }
        do { _ = try MobileSave(name: "large.zip", size: MobileSave.limit + 1); fatalError("oversize ZIP accepted") } catch {}
        do { _ = try MobileSave(name: "negative.zip", size: -1); fatalError("negative ZIP size accepted") } catch {}
        let save = try MobileSave(name: name, size: zip.count)
        defer { save.cleanup() }
        precondition(save.mimeType == mime)
        precondition(save.file.deletingLastPathComponent().lastPathComponent.hasPrefix("ReadMD-Export-"))
        do { try save.verify(destination); fatalError("unsealed ZIP accepted") } catch {}
        do { try save.append(index: 1, base64: zip.prefix(1).base64EncodedString()); fatalError("out-of-order ZIP accepted") } catch {}
        do { try save.append(index: 0, base64: "!!!!"); fatalError("invalid ZIP chunk accepted") } catch {}
        do { try save.seal(chunks: 0); fatalError("incomplete ZIP accepted") } catch {}
        var chunks = 0
        for offset in stride(from: 0, to: zip.count, by: 32_768) {
            try save.append(index: chunks, base64: zip.subdata(in: offset..<min(zip.count, offset + 32_768)).base64EncodedString())
            chunks += 1
        }
        do { try save.seal(chunks: chunks + 1); fatalError("wrong ZIP chunk count accepted") } catch {}
        try save.seal(chunks: chunks)
        let stored = try Data(contentsOf: save.file)
        precondition(stored == zip)
        do { try save.append(index: chunks, base64: "YQ=="); fatalError("sealed ZIP was mutable") } catch {}
        if readback {
            try zip.write(to: destination)
            try save.verify(destination)
            var changed = zip; changed[changed.count / 2] ^= 1
            try changed.write(to: destination)
            do { try save.verify(destination); fatalError("same-size ZIP corruption accepted") } catch {}
            try zip.dropLast().write(to: destination)
            do { try save.verify(destination); fatalError("truncated ZIP accepted") } catch {}
            var oversized = zip; oversized.append(0)
            try oversized.write(to: destination)
            do { try save.verify(destination); fatalError("oversized ZIP accepted") } catch {}
            try changed.write(to: save.file); try changed.write(to: destination)
            do { try save.verify(destination); fatalError("mutated staging and ZIP target accepted") } catch {}
        }
        let temporary = save.file
        save.cleanup()
        precondition(!FileManager.default.fileExists(atPath: temporary.path))
    }
}
