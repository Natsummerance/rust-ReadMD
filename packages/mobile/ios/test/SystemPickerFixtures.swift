import Foundation
import PDFKit

/// Deterministic valid PDF fixture for transport verification, not an assertion
/// about ReadMD's PDF rendering. Offsets and stream length are calculated.
enum SystemPickerFixtures {
    /// Complete offline HTML fixture for byte transport, not HTML-exporter or
    /// browser-rendering acceptance. Keep BOM/CRLF/Unicode and an inline image.
    static var html: Data {
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"><path d=\"M0 0h8v8H0z\" fill=\"red\"/></svg>"
        let image = Data(svg.utf8).base64EncodedString()
        let source = "<!DOCTYPE html>\r\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>HTML 保存夹具</title><style>body{font-family:system-ui}</style></head>\r\n<body><h1>中文副本 café 🙂</h1><p>离线正文</p><img alt=\"内联图片\" src=\"data:image/svg+xml;base64,\(image)\"></body></html>\r\n"
        return Data([0xef, 0xbb, 0xbf]) + Data(source.utf8)
    }

    static var pdf: Data {
        let stream = "BT /F1 12 Tf 36 100 Td (ReadMD Files transport fixture) Tj ET\n"
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 180] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Length \(stream.utf8.count) >>\nstream\n\(stream)endstream"
        ]
        var bytes = Data("%PDF-1.4\n".utf8)
        var offsets = [0]
        for (index, object) in objects.enumerated() {
            offsets.append(bytes.count)
            bytes.append(Data("\(index + 1) 0 obj\n\(object)\nendobj\n".utf8))
        }
        let xref = bytes.count
        bytes.append(Data("xref\n0 6\n0000000000 65535 f \n".utf8))
        for offset in offsets.dropFirst() { bytes.append(Data(String(format: "%010d 00000 n \n", offset).utf8)) }
        bytes.append(Data("trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n\(xref)\n%%EOF\n".utf8))
        precondition(PDFDocument(data: bytes)?.pageCount == 1)
        return bytes
    }
}
