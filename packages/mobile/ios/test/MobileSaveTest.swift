import Foundation

@main
struct MobileSaveTest {
    static func main() throws {
        let destination = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent(UUID().uuidString + ".md")
        defer { try? FileManager.default.removeItem(at: destination) }
        let content = Data("# 中文测试\r\n".utf8)
        let save = try MobileSave(name: "文档.md", size: content.count)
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
        try htmlSave.append(index: 0, base64: html.base64EncodedString())
        try htmlSave.seal(chunks: 1)
        try html.write(to: destination)
        try htmlSave.verify(destination)
        htmlSave.cleanup()
        print("MobileSave: order, payload, verified copy, mismatch and cleanup passed")
    }
}
