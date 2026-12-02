package org.readmd.mobile;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Arrays;
import java.util.Base64;
import java.util.Comparator;
import java.util.stream.Stream;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipOutputStream;

/** Bounded transfer, close/readback confirmation and private-file cleanup; no device claim. */
public final class ExportStoreCheck {
    private static int checks;
    private interface Checked { void run() throws Exception; }
    private static void check(boolean value, String message) {
        if (!value) throw new AssertionError(message);
        checks++;
    }
    private static void rejects(Checked work, String message) throws Exception {
        try { work.run(); } catch (IOException expected) { checks++; return; }
        throw new AssertionError(message);
    }

    public static void main(String[] args) throws Exception {
        Path base = Paths.get(args[0]); Files.createDirectories(base);
        Path directory = Files.createTempDirectory(base, "exports-");
        try {
            byte[] content = "# 中文另存\r\n\n草稿 📝\n".getBytes(StandardCharsets.UTF_8);
            try (ExportStore store = new ExportStore(directory, "中文笔记.MD", content.length)) {
                rejects(() -> store.copyTo(new ByteArrayOutputStream(), () -> true), "unsealed snapshot cannot be written");
                rejects(() -> store.requireStandalone(source -> {}, () -> true), "unsealed content cannot be inspected as a completed export");
                store.append(0, encode(content)); store.seal(1);
                store.requireStandalone(source -> check(Arrays.equals(source, content), "gate inspects exact sealed BOM/newline bytes"), () -> true);
                rejects(() -> store.requireStandalone(source -> { throw new IOException("export_relative_images_not_supported"); }, () -> true), "relative-resource refusal propagates before picker");
                rejects(() -> store.requireStandalone(source -> { throw new IOException("directory_import_analysis_failed"); }, () -> true), "parser failure is not treated as zero images");
                rejects(() -> store.requireStandalone(source -> { throw new AssertionError("cancel must precede analysis"); }, () -> false), "canceled snapshot does not reach parser");
                ByteArrayOutputStream output = new ByteArrayOutputStream();
                store.copyTo(output, () -> true);
                check(Arrays.equals(content, output.toByteArray()), "UTF-8 bytes and line endings survive export");
                store.verify(new ByteArrayInputStream(content), () -> true);
                check(true, "identical provider readback accepted");
                byte[] changed = content.clone(); changed[0] ^= 1;
                rejects(() -> store.verify(new ByteArrayInputStream(changed), () -> true), "same-length corruption rejected");
                rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(content, content.length - 1)), () -> true), "truncated provider readback rejected");
                rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(content, content.length + 1)), () -> true), "oversized provider readback rejected");
                rejects(() -> store.verify(null, () -> true), "unreadable provider not acknowledged saved");
                rejects(() -> store.verify(new ByteArrayInputStream(content), () -> false), "cancelled readback not acknowledged saved");
                rejects(() -> store.copyTo(new ByteArrayOutputStream(), () -> false), "cancelled write stops");
                rejects(() -> store.copyTo(new OutputStream() {
                    @Override public void write(int value) throws IOException { throw new IOException("provider interrupted"); }
                }, () -> true), "provider write error propagated");
            }
            check(entries(directory) == 1, "successful and failed writes leave no private snapshot after close");
            check("application/pdf".equals(ExportStore.mimeType("中文报告.PDF")), "PDF uses its native document MIME type");
            check("application/epub+zip".equals(ExportStore.mimeType("中文书籍.EPUB")), "EPUB uses its native document MIME type");
            check("application/zip".equals(ExportStore.mimeType("Markdown和图片.ZIP")), "ZIP uses its native archive MIME type");
            check("text/html".equals(ExportStore.mimeType("中文报告.HTML")), "HTML uses its native document MIME type");
            check("text/html".equals(ExportStore.mimeType("report.htm")), "HTM uses its native document MIME type");
            check("text/markdown".equals(ExportStore.mimeType("notes.md")), "Markdown keeps its MIME type");
            check("text/plain".equals(ExportStore.mimeType("notes.txt")), "text keeps its MIME type");
            byte[] pdf = "%PDF-1.7\n\u0000\u00ff\n%%EOF".getBytes(StandardCharsets.ISO_8859_1);
            try (ExportStore store = new ExportStore(directory, "报告.pdf", pdf.length)) {
                store.append(0, encode(pdf)); store.seal(1);
                store.requireStandalone(source -> { throw new AssertionError("PDF is not Markdown"); }, () -> true);
                check(true, "PDF artifact bypasses bare Markdown resource gate");
                ByteArrayOutputStream result = new ByteArrayOutputStream();
                store.copyTo(result, () -> true);
                store.verify(new ByteArrayInputStream(result.toByteArray()), () -> true);
                check(Arrays.equals(pdf, result.toByteArray()), "binary PDF bytes are copied and verified unchanged");
                rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(pdf, pdf.length - 1)), () -> true), "truncated PDF cannot be acknowledged");
            }
            for (String name : new String[] {"完整.html", "complete.htm"}) try (ExportStore store = new ExportStore(directory, name, content.length)) {
                store.append(0, encode(content)); store.seal(1);
                store.requireStandalone(source -> { throw new AssertionError("HTML is already a standalone artifact"); }, () -> true);
                check(true, "HTML/HTM artifact bypasses Markdown gate");
            }
            verifyEpub(directory, epubFixture());
            if (args.length > 1 && !"--docx".equals(args[1])) verifyEpub(directory, Files.readAllBytes(Paths.get(args[1])));
            check(entries(directory) == 1, "EPUB success, corruption and cancellation clean private snapshots");
            verifyZip(directory, zipFixture());
            if (args.length > 2 && !"--docx".equals(args[1])) verifyZip(directory, Files.readAllBytes(Paths.get(args[2])));
            check(entries(directory) == 1, "ZIP success, corruption and cancellation clean only private snapshots");
            verifyDocx(directory, docxFixture());
            if (args.length > 2 && "--docx".equals(args[1])) verifyDocx(directory, Files.readAllBytes(Paths.get(args[2])));
            check(entries(directory) == 1, "DOCX verification and cancellation clean only private snapshots");
            for (String name : new String[]{"../escape.md", "a/b.md", "a\\b.md", ".hidden.md", "evil.exe", "a.md\u0000", "../escape.zip", "a/b.zip", "a\\b.ZIP", ".hidden.zip", "file:///copy.zip", "copy.zip.exe", "copy.zip\u0000", null}) {
                rejects(() -> ExportStore.checkedName(name), "unsafe export name rejected");
            }
            rejects(() -> new ExportStore(directory, "large.md", ExportStore.MAX_BYTES + 1), "oversize metadata rejected before file creation");
            rejects(() -> new ExportStore(directory, "negative.md", -1), "negative metadata rejected before file creation");
            check(entries(directory) == 1, "invalid begin leaves no private file");
            try (ExportStore store = new ExportStore(directory, "empty.txt", 0)) {
                store.seal(0); store.verify(new ByteArrayInputStream(new byte[0]), () -> true);
                check(true, "empty document can be confirmed");
            }
            try (ExportStore store = new ExportStore(directory, "unfinished.md", content.length)) {
                rejects(() -> store.append(1, encode(content)), "out-of-order chunk rejected");
                rejects(() -> store.append(0, "!!!!"), "malformed base64 rejected");
                rejects(() -> store.append(0, encode(new byte[ExportStore.CHUNK_BYTES + 1])), "oversize decoded chunk rejected");
                rejects(() -> store.append(0, new String(new char[ExportStore.MAX_ENCODED_CHUNK + 1]).replace('\0', 'A')), "oversize encoded chunk rejected");
                rejects(() -> store.seal(0), "incomplete snapshot cannot reach picker");
                store.append(0, encode(content));
                rejects(() -> store.append(0, encode(content)), "duplicate chunk rejected");
                rejects(() -> store.seal(2), "wrong final chunk count rejected");
                store.seal(1);
                rejects(() -> store.append(1, "YQ=="), "sealed snapshot immutable");
            }
            check(entries(directory) == 1, "cancelled upload cleanup removes partial snapshot");
            byte[] chunk = new byte[ExportStore.CHUNK_BYTES]; Arrays.fill(chunk, (byte)42);
            try (ExportStore store = new ExportStore(directory, "limit.md", ExportStore.MAX_BYTES)) {
                int total = (int)(ExportStore.MAX_BYTES / ExportStore.CHUNK_BYTES);
                for (int at = 0; at < total; at++) store.append(at, encode(chunk));
                store.seal(total);
                store.verify(new InputStream() {
                    long remaining = ExportStore.MAX_BYTES;
                    @Override public int read() { if (remaining == 0) return -1; remaining--; return 42; }
                    @Override public int read(byte[] target, int offset, int length) {
                        if (remaining == 0) return -1;
                        int size = (int)Math.min(remaining, length); Arrays.fill(target, offset, offset + size, (byte)42); remaining -= size; return size;
                    }
                }, () -> true);
                check(true, "exact 32 MiB limit streams and verifies without whole-file buffering");
            }
            Files.write(directory.resolve("save-dead.part"), content);
            Files.write(directory.resolve("keep.md"), content);
            ExportStore.cleanStale(directory);
            check(!Files.exists(directory.resolve("save-dead.part")), "process-death snapshot removed at startup");
            check(Files.exists(directory.resolve("keep.md")), "startup cleanup keeps unrelated files");
        } finally {
            try (Stream<Path> paths = Files.walk(directory)) {
                for (Path path : (Iterable<Path>)paths.sorted(Comparator.reverseOrder())::iterator) Files.delete(path);
            }
        }
        System.out.println("PASS: " + checks + " export storage/verification checks (host JDK; no device claim)");
    }
    private static String encode(byte[] bytes) { return Base64.getEncoder().encodeToString(bytes); }
    private static long entries(Path directory) throws IOException { try (Stream<Path> paths = Files.walk(directory)) { return paths.count(); } }
    private static void verifyEpub(Path directory, byte[] epub) throws Exception {
        check(epub.length > 58 && epub[0] == 'P' && epub[1] == 'K', "test exercises a real ZIP artifact");
        try (ExportStore store = new ExportStore(directory, "冻结书籍.epub", epub.length)) {
            int chunks = 0;
            for (int at = 0; at < epub.length; at += ExportStore.CHUNK_BYTES)
                store.append(chunks++, encode(Arrays.copyOfRange(epub, at, Math.min(epub.length, at + ExportStore.CHUNK_BYTES))));
            store.seal(chunks);
            store.requireStandalone(source -> { throw new AssertionError("EPUB must never enter the Markdown decoder"); }, () -> true);
            rejects(() -> store.requireStandalone(source -> { throw new AssertionError("canceled EPUB must not be inspected"); }, () -> false), "canceled EPUB does not reach picker admission");
            ByteArrayOutputStream copied = new ByteArrayOutputStream(); store.copyTo(copied, () -> true);
            check(Arrays.equals(epub, copied.toByteArray()), "EPUB binary survives chunking and provider write unchanged");
            store.verify(new ByteArrayInputStream(copied.toByteArray()), () -> true);
            byte[] corrupt = epub.clone(); corrupt[corrupt.length / 2] ^= 1;
            rejects(() -> store.verify(new ByteArrayInputStream(corrupt), () -> true), "same-size EPUB corruption cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(epub, epub.length - 1)), () -> true), "truncated EPUB cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(epub), () -> false), "canceled EPUB readback cannot be acknowledged");
            rejects(() -> store.copyTo(new ByteArrayOutputStream(), () -> false), "canceled EPUB never writes provider bytes");
            // Mutating both a private staging file and the destination must not
            // replace the digest bound when JS finished the transfer.
            try (Stream<Path> paths = Files.list(directory)) {
                Path temporary = paths.filter(path -> path.getFileName().toString().startsWith("save-")).findFirst().orElseThrow(AssertionError::new);
                Files.write(temporary, corrupt);
            }
            ByteArrayOutputStream polluted = new ByteArrayOutputStream(); store.copyTo(polluted, () -> true);
            rejects(() -> store.verify(new ByteArrayInputStream(polluted.toByteArray()), () -> true), "changed staging and target cannot replace sealed EPUB digest");
        }
    }

    private static void verifyZip(Path directory, byte[] zip) throws Exception {
        byte[] original = zip.clone();
        try (ExportStore store = new ExportStore(directory, "Markdown和图片.ZIP", zip.length)) {
            rejects(() -> store.copyTo(new ByteArrayOutputStream(), () -> true), "unsealed ZIP cannot reach provider");
            int chunks = 0;
            for (int at = 0; at < zip.length; at += ExportStore.CHUNK_BYTES)
                store.append(chunks++, encode(Arrays.copyOfRange(zip, at, Math.min(zip.length, at + ExportStore.CHUNK_BYTES))));
            store.seal(chunks);
            store.requireStandalone(source -> { throw new AssertionError("ZIP is opaque, not Markdown or an archive to extract"); }, () -> true);
            check(true, "ZIP bypasses bare Markdown resource gate without opening archive entries");
            rejects(() -> store.requireStandalone(source -> { throw new AssertionError("canceled ZIP must not be inspected"); }, () -> false), "canceled ZIP cannot pass picker admission");
            rejects(() -> store.append(0, "YQ=="), "sealed ZIP cannot be appended");
            ByteArrayOutputStream copied = new ByteArrayOutputStream(); store.copyTo(copied, () -> true);
            check(Arrays.equals(zip, copied.toByteArray()), "ZIP and image bytes survive native chunks/provider write exactly");
            store.verify(new ByteArrayInputStream(copied.toByteArray()), () -> true);
            byte[] corrupt = zip.clone(); corrupt[corrupt.length / 2] ^= 1;
            rejects(() -> store.verify(new ByteArrayInputStream(corrupt), () -> true), "same-size ZIP corruption cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(zip, zip.length - 1)), () -> true), "truncated ZIP cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(zip, zip.length + 1)), () -> true), "oversized ZIP cannot be acknowledged");
            rejects(() -> store.verify(null, () -> true), "unreadable ZIP target cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(zip), () -> false), "canceled ZIP readback cannot be acknowledged");
            ByteArrayOutputStream canceled = new ByteArrayOutputStream();
            rejects(() -> store.copyTo(canceled, () -> false), "canceled ZIP does not write provider bytes");
            check(canceled.size() == 0, "ZIP cancellation precedes first provider write");
            rejects(() -> store.copyTo(new OutputStream() {
                @Override public void write(int value) throws IOException { throw new IOException("provider interrupted"); }
            }, () -> true), "ZIP provider write failure propagates without success");
            try (Stream<Path> paths = Files.list(directory)) {
                Path temporary = paths.filter(path -> path.getFileName().toString().startsWith("save-")).findFirst().orElseThrow(AssertionError::new);
                Files.write(temporary, corrupt);
            }
            ByteArrayOutputStream polluted = new ByteArrayOutputStream(); store.copyTo(polluted, () -> true);
            rejects(() -> store.verify(new ByteArrayInputStream(polluted.toByteArray()), () -> true), "changed staging and target cannot redefine sealed ZIP digest");
            check(Arrays.equals(zip, original), "native ZIP save does not change source bytes");
        }
    }

    private static void verifyDocx(Path directory, byte[] docx) throws Exception {
        check("application/vnd.openxmlformats-officedocument.wordprocessingml.document".equals(ExportStore.mimeType("文字.DOCX")), "DOCX has the exact native Word MIME");
        try (ExportStore store = new ExportStore(directory, "冻结文档.docx", docx.length)) {
            int chunks = 0;
            for (int at = 0; at < docx.length; at += ExportStore.CHUNK_BYTES)
                store.append(chunks++, encode(Arrays.copyOfRange(docx, at, Math.min(docx.length, at + ExportStore.CHUNK_BYTES))));
            store.seal(chunks);
            store.requireStandalone(source -> { throw new AssertionError("DOCX is a sealed binary artifact, not Markdown"); }, () -> true);
            rejects(() -> store.requireStandalone(source -> {}, () -> false), "canceled DOCX cannot enter the picker");
            ByteArrayOutputStream copied = new ByteArrayOutputStream(); store.copyTo(copied, () -> true);
            store.verify(new ByteArrayInputStream(copied.toByteArray()), () -> true);
            check(Arrays.equals(docx, copied.toByteArray()), "DOCX writer bytes reach target unchanged");
            byte[] corrupt = docx.clone(); corrupt[corrupt.length / 2] ^= 1;
            rejects(() -> store.verify(new ByteArrayInputStream(corrupt), () -> true), "corrupt DOCX readback cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(Arrays.copyOf(docx, docx.length - 1)), () -> true), "truncated DOCX cannot be acknowledged");
            rejects(() -> store.verify(new ByteArrayInputStream(docx), () -> false), "canceled DOCX readback cannot be acknowledged");
            ByteArrayOutputStream canceled = new ByteArrayOutputStream();
            rejects(() -> store.copyTo(canceled, () -> false), "canceled DOCX cannot write target bytes");
            check(canceled.size() == 0, "DOCX cancellation precedes the first target write");
        }
    }

    private static byte[] docxFixture() throws IOException {
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(output)) {
            for (String[] part : new String[][] {
                {"[Content_Types].xml", "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>"},
                {"_rels/.rels", "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>"},
                {"word/document.xml", "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body><w:p><w:r><w:t>Frozen Word</w:t></w:r></w:p></w:body></w:document>"}
            }) {
                zip.putNextEntry(new ZipEntry(part[0])); zip.write(part[1].getBytes(StandardCharsets.UTF_8)); zip.closeEntry();
            }
        }
        return output.toByteArray();
    }

    private static byte[] zipFixture() throws IOException {
        StringBuilder body = new StringBuilder("\ufeff# Markdown和图片\r\n\r\n![图](images/红 图.png)\r\n");
        for (int at = 0; at < 4000; at++) body.append("中文行 ").append(at).append(" 📝\r\n");
        byte[] png = Base64.getDecoder().decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aXioAAAAASUVORK5CYII=");
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(output)) {
            String[] names = {"note.md", "images/红 图.png"};
            byte[][] sources = {body.toString().getBytes(StandardCharsets.UTF_8), png};
            for (int at = 0; at < names.length; at++) {
                CRC32 crc = new CRC32(); crc.update(sources[at]);
                ZipEntry entry = new ZipEntry(names[at]); entry.setMethod(ZipEntry.STORED); entry.setSize(sources[at].length); entry.setCrc(crc.getValue());
                zip.putNextEntry(entry); zip.write(sources[at]); zip.closeEntry();
            }
        }
        byte[] bytes = output.toByteArray();
        check(bytes.length > ExportStore.CHUNK_BYTES * 2, "trusted Markdown/image ZIP fixture spans several native chunks");
        return bytes;
    }
    private static byte[] epubFixture() throws IOException {
        ByteArrayOutputStream output = new ByteArrayOutputStream();
        try (ZipOutputStream zip = new ZipOutputStream(output)) {
            byte[] mime = "application/epub+zip".getBytes(StandardCharsets.US_ASCII);
            CRC32 crc = new CRC32(); crc.update(mime);
            ZipEntry first = new ZipEntry("mimetype"); first.setMethod(ZipEntry.STORED); first.setSize(mime.length); first.setCrc(crc.getValue());
            zip.putNextEntry(first); zip.write(mime); zip.closeEntry();
            for (String[] entry : new String[][] {
                {"META-INF/container.xml", "<container xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles><rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>"},
                {"OEBPS/content.opf", "<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\"><manifest><item id=\"body\" href=\"body.xhtml\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"body\"/></spine></package>"},
                {"OEBPS/body.xhtml", "<html xmlns=\"http://www.w3.org/1999/xhtml\"><head><title>Frozen</title></head><body><h1>EPUB</h1></body></html>"}
            }) {
                zip.putNextEntry(new ZipEntry(entry[0])); zip.write(entry[1].getBytes(StandardCharsets.UTF_8)); zip.closeEntry();
            }
        }
        return output.toByteArray();
    }
}
