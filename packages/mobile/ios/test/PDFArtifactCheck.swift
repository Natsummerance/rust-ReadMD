import Foundation
import PDFKit
import CoreGraphics
import ImageIO
import UniformTypeIdentifiers
import CryptoKit

/// Host-side native inspection of the PDF copied independently from the owned
/// simulator's Documents. It does not generate or repair the exported PDF.
/// A page PNG is retained for a separate human/model visual assessment of the
/// formula ink; PDF parsing/text checks alone cannot certify formula layout.
enum InspectionError: Error { case rejected(String) }
func require(_ value: Bool, _ code: String) throws {
    if !value { throw InspectionError.rejected(code) }
}
func inspect() throws {
    let arguments = CommandLine.arguments
    try require(arguments.count == 3, "usage_owned_run_and_copied_pdf_required")
    let root = URL(fileURLWithPath: arguments[1], isDirectory: true).resolvingSymlinksInPath().standardizedFileURL
    let pdf = URL(fileURLWithPath: arguments[2]).resolvingSymlinksInPath().standardizedFileURL
    try require(FileManager.default.fileExists(atPath: root.appendingPathComponent(".owned-ios-pdf-qa").path), "owner_marker_required")
    try require(pdf.path.hasPrefix(root.path + "/cases/saved/retained/") && pdf.lastPathComponent == "actual-export.pdf", "only_owned_copied_pdf_allowed")
    let attributes = try FileManager.default.attributesOfItem(atPath: pdf.path)
    try require(attributes[.type] as? FileAttributeType == .typeRegular && ((attributes[.size] as? NSNumber)?.intValue ?? Int.max) <= 32 * 1024 * 1024, "invalid_or_oversized_pdf")
    let bytes = try Data(contentsOf: pdf)
    try require(bytes.starts(with: Data("%PDF-".utf8)), "pdf_header_missing")
    guard let document = PDFDocument(data: bytes) else { throw InspectionError.rejected("pdfkit_parse_failed") }
    try require(document.pageCount > 0 && document.pageCount <= 4 && !document.isEncrypted, "unexpected_pdf_pages")
    let text = document.string ?? ""
    let chinesePresent = text.contains("中文导出核验")
    let englishPresent = text.contains("READMD PDF QA") && text.contains("Inline formula") && text.contains("Display formula")
    let output = pdf.deletingLastPathComponent().appendingPathComponent("pdfkit-inspection", isDirectory: true)
    try require(!FileManager.default.fileExists(atPath: output.path), "inspection_output_already_exists")
    try FileManager.default.createDirectory(at: output, withIntermediateDirectories: false)
    var rendered: [[String: Any]] = []
    var totalRed = 0, totalBlue = 0
    for index in 0..<document.pageCount {
        guard let page = document.page(at: index) else { throw InspectionError.rejected("pdfkit_page_missing") }
        let bounds = page.bounds(for: .mediaBox)
        try require(bounds.width.isFinite && bounds.height.isFinite && bounds.width > 0 && bounds.height > 0, "invalid_page_bounds")
        let scale = min(2, 1500 / max(bounds.width, bounds.height))
        let width = Int(ceil(bounds.width * scale)), height = Int(ceil(bounds.height * scale))
        guard let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: width * 4,
                                      space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
            throw InspectionError.rejected("page_context_failed")
        }
        context.setFillColor(CGColor(red: 1, green: 1, blue: 1, alpha: 1)); context.fill(CGRect(x: 0, y: 0, width: CGFloat(width), height: CGFloat(height)))
        context.scaleBy(x: scale, y: scale); context.translateBy(x: -bounds.minX, y: -bounds.minY)
        page.draw(with: .mediaBox, to: context)
        guard let image = context.makeImage(), let memory = context.data else { throw InspectionError.rejected("page_render_failed") }
        let pixels = memory.bindMemory(to: UInt8.self, capacity: width * height * 4)
        var red = 0, blue = 0
        for offset in stride(from: 0, to: width * height * 4, by: 4) {
            let r = pixels[offset], g = pixels[offset + 1], b = pixels[offset + 2]
            if r > 150 && g < 110 && b < 110 { red += 1 }
            if b > 150 && r < 110 && g < 130 { blue += 1 }
        }
        let name = "page-\(index + 1).png"
        guard let destination = CGImageDestinationCreateWithURL(output.appendingPathComponent(name) as CFURL, UTType.png.identifier as CFString, 1, nil) else {
            throw InspectionError.rejected("page_png_destination_failed")
        }
        CGImageDestinationAddImage(destination, image, nil)
        try require(CGImageDestinationFinalize(destination), "page_png_write_failed")
        totalRed += red; totalBlue += blue
        rendered.append(["file": name, "width": width, "height": height, "red_pixels": red, "blue_pixels": blue])
    }
    let report: [String: Any] = ["pdfkit_parse": true, "pages": document.pageCount, "bytes": bytes.count,
        "sha256": SHA256.hash(data: bytes).map { String(format: "%02x", $0) }.joined(),
        "chinese_text_present": chinesePresent, "expected_english_text_present": englishPresent,
        "synthetic_two_color_image_visible": totalRed > 50 && totalBlue > 50, "page_images": rendered,
        "formula_visual_verified": false, "formula_visual_review_required": true,
        "system_quick_look_opened": false, "readmd_pdf_reader_verified": false]
    let encoded = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
    try encoded.write(to: output.appendingPathComponent("report.json"), options: .withoutOverwriting)
    print(String(decoding: encoded, as: UTF8.self))
    // Preserve actual page images even when text extraction is the first
    // failure, so missing Unicode mappings can be distinguished from no ink.
    try require(chinesePresent, "pdfkit_chinese_text_missing")
    try require(englishPresent, "pdfkit_expected_text_missing")
    try require(totalRed > 50 && totalBlue > 50, "synthetic_image_not_visible")
}
do { try inspect() }
catch InspectionError.rejected(let code) {
    print("{\"ok\":false,\"error_code\":\"\(code)\"}"); exit(1)
}
catch { print("{\"ok\":false,\"error_code\":\"native_pdf_inspection_failed\"}"); exit(1) }
