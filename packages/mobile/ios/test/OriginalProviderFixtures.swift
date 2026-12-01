import Foundation

/// Synthetic documents only. They live in a different App container from the
/// complete ReadMD candidate and are exposed by the system's local Files provider.
enum OriginalProviderFixtures {
    static let fixtureBundle = "org.readmd.mobile.originalqa"
    static let fixtureFolder = "ReadMD Original QA"
    static let documentName = "ReadMD-Original-BOM-CRLF.md"
    static let documentStem = "ReadMD-Original-BOM-CRLF"
    static let sentinelName = "ReadMD-Original-Sentinel.txt"
    static let initialText = "# Provider fixture\r\nOriginal café 🙂 中文.\r\n"
    static let externalText = "# Provider fixture\r\nExternal App changed the original.\r\n"
    static let insertion = "\nREADMD LOCAL EDIT.\n"
    static let canceledDraft = "# Unsaved local draft\nPICKER CANCEL MUST KEEP THIS.\n"
    static let sentinel = Data("OWNED TEST SENTINEL. NEVER REPLACE.\r\n".utf8)
    static let bom = Data([0xef, 0xbb, 0xbf])
    static var initialBytes: Data { bom + Data(initialText.utf8) }
    static var externalBytes: Data { bom + Data(externalText.utf8) }
    static func lf(_ text: String) -> String {
        text.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n")
    }
    /// Independently derive the required disk bytes from the visible editor
    /// value captured BEFORE saving, rather than from a backend acknowledgement.
    static func requiredBytes(forVisibleEditor text: String) -> Data {
        bom + Data(lf(text).replacingOccurrences(of: "\n", with: "\r\n").utf8)
    }
}
