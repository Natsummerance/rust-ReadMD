package org.readmd.mobile;

import com.google.gson.*;
import java.awt.image.BufferedImage;
import javax.imageio.ImageIO;
import java.io.*;
import java.nio.charset.Charset;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.BooleanSupplier;
import java.util.stream.Stream;

/** Real production Rust parser/image decoder -> C JNI -> NativeKernel byte[]
 * -> DirectoryImport/ExportStore. Only the provider tree and JSON-to-Resources
 * adapter are test fixtures. No Android picker/grant/UI or review-state claim. */
public final class NativeDirectoryImportCheck {
    private static int checks, cases;
    private static String currentCase;
    private static final List<String> passed = new ArrayList<>();
    private static byte[] png;
    private static Path root;
    private interface Checked { void run() throws Exception; }
    private static void check(boolean value, String reason) {
        if (!value) throw new AssertionError(reason);
        checks++;
    }
    private static void scenario(String name, Checked work) throws Exception {
        currentCase = name; work.run(); cases++; passed.add(name);
        System.out.println("PASS: " + name);
    }
    private static void fails(Checked work, String code) throws Exception {
        try { work.run(); throw new AssertionError("accepted " + code); }
        catch (IOException error) { check(code.equals(error.getMessage()), "expected " + code + ", got " + error.getMessage()); }
    }
    private static byte[] utf8(String value) { return value.getBytes(StandardCharsets.UTF_8); }
    // Same bounded constant-code fixtures as mobile_import_resources_tests.rs.
    // They never invoke a host WebP codec, and all canvases are at most 4x4.
    private static void little(ByteArrayOutputStream out, int value, int count) {
        for (int at = 0; at < count; at++) out.write((value >>> (8 * at)) & 255);
    }
    private static byte[] webpChunk(String kind, byte[] payload) {
        if (kind.length() != 4 || payload.length > 4096) throw new AssertionError("bounded WebP fixture chunk");
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] tag = kind.getBytes(StandardCharsets.US_ASCII); out.write(tag, 0, tag.length);
        little(out, payload.length, 4); out.write(payload, 0, payload.length);
        if ((payload.length & 1) != 0) out.write(0);
        return out.toByteArray();
    }
    private static byte[] webpRiff(byte[]... chunks) {
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        for (byte[] chunk : chunks) body.write(chunk, 0, chunk.length);
        byte[] payload = body.toByteArray(); ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] riff = utf8("RIFF"), webp = utf8("WEBP"); out.write(riff, 0, riff.length);
        little(out, payload.length + 4, 4); out.write(webp, 0, webp.length); out.write(payload, 0, payload.length);
        return out.toByteArray();
    }
    private static void smallWebp(int width, int height) {
        if (width < 1 || width > 4 || height < 1 || height > 4) throw new AssertionError("no oversized or OOM WebP fixtures");
    }
    private static byte[] webpPrefix(int width, int height, byte[] bits) {
        smallWebp(width, height); ByteArrayOutputStream out = new ByteArrayOutputStream(); out.write(0x2f);
        little(out, (width - 1) | ((height - 1) << 14) | (1 << 28), 4);
        out.write(bits, 0, bits.length); return out.toByteArray();
    }
    private static final class WebpBits {
        final byte[] bytes = new byte[32]; int at;
        void write(int value, int count) {
            for (int bit = 0; bit < count; bit++) { bytes[at / 8] |= ((value >>> bit) & 1) << (at % 8); at++; }
        }
        void single(int symbol) { write(1, 1); write(0, 1); write(1, 1); write(symbol, 8); }
        byte[] result() { return Arrays.copyOf(bytes, (at + 7) / 8); }
    }
    private static byte[] webpLossless(int width, int height, int red, int green, int blue, int alpha) {
        WebpBits bits = new WebpBits(); bits.write(0, 3); // no transforms/cache/meta-Huffman
        for (int symbol : new int[]{green, red, blue, alpha, 1}) bits.single(symbol);
        return webpPrefix(width, height, bits.result());
    }
    private static byte[] webpExtended(int width, int height) {
        smallWebp(width, height); ByteArrayOutputStream out = new ByteArrayOutputStream();
        out.write(0x12); little(out, 0, 3); little(out, width - 1, 3); little(out, height - 1, 3);
        return webpChunk("VP8X", out.toByteArray());
    }
    private static byte[] webpFrame(int width, int height, int x, byte[] image) {
        smallWebp(width, height); ByteArrayOutputStream out = new ByteArrayOutputStream();
        for (int value : new int[]{x / 2, 0, width - 1, height - 1, 20}) little(out, value, 3);
        out.write(2); out.write(image, 0, image.length); return webpChunk("ANMF", out.toByteArray());
    }
    private static byte[] staticWebp() { return webpRiff(webpChunk("VP8L", webpLossless(3, 2, 11, 22, 33, 111))); }
    private static byte[] losslessAnimation() {
        return webpRiff(webpExtended(4, 2), webpChunk("ANIM", new byte[6]),
                webpFrame(2, 2, 0, webpChunk("VP8L", webpLossless(2, 2, 200, 0, 0, 255))),
                webpFrame(2, 2, 2, webpChunk("VP8L", webpLossless(2, 2, 0, 0, 200, 255))));
    }
    private static byte[] safeLossyHeader() {
        // A 1x1 header only, deliberately not a full image. The new whitelist
        // rejects its VP8 chunk before any decoder; never use huge dimensions.
        return webpChunk("VP8 ", new byte[]{0x10, 0, 0, (byte)0x9d, 1, 0x2a, 1, 0, 1, 0});
    }
    private static byte[] withBom(byte[] bom, byte[] bytes) {
        byte[] result = Arrays.copyOf(bom, bom.length + bytes.length);
        System.arraycopy(bytes, 0, result, bom.length, bytes.length); return result;
    }
    private static String hash(byte[] bytes) throws Exception {
        StringBuilder value = new StringBuilder();
        for (byte part : MessageDigest.getInstance("SHA-256").digest(bytes)) value.append(String.format(Locale.ROOT, "%02x", part & 255));
        return value.toString();
    }
    private static String identity(Path path) throws IOException {
        try {
            BasicFileAttributes attrs = Files.readAttributes(path, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
            return attrs.fileKey() + ":" + attrs.lastModifiedTime() + ":" + attrs.size() + ":" + hash(Files.readAllBytes(path));
        } catch (IOException error) { throw error; }
        catch (Exception error) { throw new IOException("test_identity_failed", error); }
    }
    private static JsonObject reply(String encoded) throws IOException {
        try {
            if (encoded == null || encoded.length() > 256 * 1024) throw new IOException("directory_import_analysis_failed");
            JsonObject value = JsonParser.parseString(encoded).getAsJsonObject();
            JsonElement ok = value.get("ok");
            if (ok == null || !ok.isJsonPrimitive() || !ok.getAsJsonPrimitive().isBoolean()) throw new IOException("directory_import_analysis_failed");
            if (!ok.getAsBoolean()) {
                String code = value.get("error_code").getAsString();
                throw new IOException(code.matches("directory_import_[a-z_]+") ? code : "directory_import_analysis_failed");
            }
            return value;
        } catch (JsonParseException | IllegalStateException | NullPointerException error) { throw new IOException("directory_import_analysis_failed", error); }
    }
    private static final class NativeResources implements DirectoryImport.Resources {
        int analyses, imageChecks;
        @Override public DirectoryImport.Analysis analyze(byte[] source) throws IOException {
            byte[] before = source.clone(); analyses++;
            JsonObject value = reply(NativeKernel.importReferencesJson(source));
            check(Arrays.equals(before, source), "JNI reference analysis does not mutate source byte array");
            JsonArray images = value.getAsJsonArray("relative_images");
            List<DirectoryImport.Reference> refs = new ArrayList<>();
            for (JsonElement image : images) {
                List<String> parts = new ArrayList<>();
                for (JsonElement part : image.getAsJsonArray()) parts.add(part.getAsString());
                refs.add(new DirectoryImport.Reference(parts));
            }
            return new DirectoryImport.Analysis(refs, value.get("remote_images").getAsInt());
        }
        @Override public void validateImage(String name, byte[] source) throws IOException {
            byte[] before = source.clone(); imageChecks++;
            reply(NativeKernel.checkImportImageJson(name, source));
            check(Arrays.equals(before, source), "JNI image decoder does not mutate image byte array");
        }
        void standalone(byte[] source) throws IOException {
            if (!analyze(source).images.isEmpty()) throw new IOException("export_relative_images_not_supported");
        }
    }
    private static class SourceTree implements DirectoryImport.Tree {
        final Path source;
        final Map<String, Path> discovered = new HashMap<>();
        final List<String> opened = new ArrayList<>();
        SourceTree(Path source) { this.source = source; discovered.put("root", source); }
        public String root() { return "root"; }
        String selected() throws IOException {
            DirectoryImport.Entry docs = children("root").stream().filter(entry -> entry.name.equals("docs")).findFirst().get();
            return children(docs.id).stream().filter(entry -> entry.name.equals("Note.md")).findFirst().get().id;
        }
        public List<DirectoryImport.Entry> children(String id) throws IOException {
            Path parent = discovered.get(id);
            if (parent == null || !Files.isDirectory(parent, LinkOption.NOFOLLOW_LINKS)) throw new IOException("directory_import_scope");
            ArrayList<DirectoryImport.Entry> result = new ArrayList<>();
            try (DirectoryStream<Path> entries = Files.newDirectoryStream(parent)) {
                for (Path entry : entries) {
                    String child = "object:" + source.relativize(entry).toString();
                    discovered.put(child, entry);
                    result.add(new DirectoryImport.Entry(child, entry.getFileName().toString(), Files.isDirectory(entry, LinkOption.NOFOLLOW_LINKS), Files.size(entry)));
                }
            }
            return result;
        }
        public InputStream open(String id) throws IOException {
            Path file = discovered.get(id);
            if (file == null || !Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS)) throw new IOException("directory_import_scope");
            opened.add(source.relativize(file).toString()); return Files.newInputStream(file, StandardOpenOption.READ);
        }
    }
    private static final class Fixture {
        final Path work, source, imports, metadata, drafts;
        final byte[] body;
        final OriginRegistry registry;
        SourceTree tree;
        final Map<String, String> original;
        Fixture(String name, byte[] body, Map<String, byte[]> images) throws Exception {
            this.body = body.clone(); work = Files.createDirectory(root.resolve(name));
            source = Files.createDirectory(work.resolve("source")); imports = Files.createDirectory(work.resolve("imports"));
            metadata = work.resolve("private/origins.bin"); drafts = work.resolve("draft-retained.bin");
            Files.createDirectory(source.resolve("docs")); Files.write(source.resolve("docs/Note.md"), body);
            for (Map.Entry<String, byte[]> image : images.entrySet()) {
                Path path = source.resolve(image.getKey()); Files.createDirectories(path.getParent()); Files.write(path, image.getValue());
            }
            Files.write(drafts, utf8("synthetic existing draft and pending-review sentinel\r\n"));
            registry = new OriginRegistry(metadata, imports, NativeDirectoryImportCheck::identity);
            tree = new SourceTree(source); original = sourceHashes();
        }
        Map<String, String> sourceHashes() throws Exception {
            TreeMap<String, String> result = new TreeMap<>();
            try (Stream<Path> files = Files.walk(source)) {
                for (Path file : (Iterable<Path>)files.filter(path -> Files.isRegularFile(path, LinkOption.NOFOLLOW_LINKS))::iterator)
                    result.put(source.relativize(file).toString(), hash(Files.readAllBytes(file)));
            }
            return result;
        }
        DirectoryImport.Result run(DirectoryImport.Resources resources, BooleanSupplier permitted) throws IOException {
            return DirectoryImport.importDocument(tree, Arrays.asList("docs", "Note.md"), tree.selected(), imports, registry, resources, permitted);
        }
        void unchanged() throws Exception {
            check(original.equals(sourceHashes()), "all synthetic source document/image bytes are unchanged");
            check(Arrays.equals(Files.readAllBytes(drafts), utf8("synthetic existing draft and pending-review sentinel\r\n")), "independent draft/review sentinel is retained (not an App review-database claim)");
        }
        void unpublished() throws IOException {
            try (Stream<Path> folders = Files.list(imports)) { check(folders.count() == 0, "failure leaves no incomplete published copy"); }
            check(!Files.exists(metadata), "failure does not fabricate an origin registration");
        }
    }
    private static Map<String, byte[]> images(String... names) {
        LinkedHashMap<String, byte[]> files = new LinkedHashMap<>();
        for (String name : names) files.put("images/" + name, png); return files;
    }
    private static void exported(Fixture fixture, String name, boolean refusal) throws Exception {
        Path exports = Files.createDirectory(fixture.work.resolve("export-" + name.replace('.', '-')));
        NativeResources parser = new NativeResources();
        try (ExportStore snapshot = new ExportStore(exports, name, fixture.body.length)) {
            int sequence = 0;
            for (int at = 0; at < fixture.body.length; at += ExportStore.CHUNK_BYTES)
                snapshot.append(sequence++, Base64.getEncoder().encodeToString(Arrays.copyOfRange(fixture.body, at, Math.min(fixture.body.length, at + ExportStore.CHUNK_BYTES))));
            snapshot.seal(sequence);
            if (refusal) fails(() -> snapshot.requireStandalone(parser::standalone, () -> true), "export_relative_images_not_supported");
            else snapshot.requireStandalone(parser::standalone, () -> true);
            ByteArrayOutputStream retained = new ByteArrayOutputStream(); snapshot.copyTo(retained, () -> true);
            check(Arrays.equals(retained.toByteArray(), fixture.body), "gate outcome leaves the sealed snapshot bytes intact");
            if (name.endsWith(".pdf") || name.endsWith(".html")) check(parser.analyses == 0, "HTML/PDF bypass the Markdown gate");
            else check(parser.analyses == 1, "Markdown/TXT gate uses the actual native parser once");
        }
        try (Stream<Path> files = Files.list(exports)) { check(files.count() == 0, "closing gate snapshot removes only its own export cache"); }
        fixture.unchanged();
    }
    private static void imported(String name, byte[] body, Map<String, byte[]> files, int expected, int remote) throws Exception {
        Fixture fixture = new Fixture(name, body, files); NativeResources parser = new NativeResources();
        DirectoryImport.Result result = fixture.run(parser, () -> true);
        check(result.images == expected && result.remoteImages == remote, "actual parser controls exact imported/local and remote counts");
        check(result.originConfirmed && fixture.registry.isRegisteredCopy(result.document.toString()), "only completed imported object has confirmed copy provenance");
        check(Arrays.equals(Files.readAllBytes(result.document), body), "raw encoding/BOM/newline document bytes survive the full native chain");
        Path bundle = result.document.getParent().getParent();
        for (Map.Entry<String, byte[]> image : files.entrySet()) check(Arrays.equals(Files.readAllBytes(bundle.resolve(image.getKey())), image.getValue()), "referenced image is independently read back with exact filename and bytes");
        check(parser.imageChecks == expected, "real Rust image decoder validates each unique copied image");
        check(fixture.tree.opened.size() == 2 * (expected + 1), "only selected document and referenced images are read and rechecked");
        check(DirectoryImport.recoveries(fixture.imports, fixture.registry).size() == 1, "complete bundle is available to verified explicit recovery");
        fixture.unchanged(); exported(fixture, "copy.md", expected != 0);
    }
    private static void rejected(String name, byte[] body, Map<String, byte[]> files, String code) throws Exception {
        Fixture fixture = new Fixture(name, body, files);
        fails(() -> fixture.run(new NativeResources(), () -> true), code);
        fixture.unpublished(); fixture.unchanged();
    }
    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("explicit empty owned work directory required");
        root = Paths.get(args[0]).toRealPath();
        if (!Files.isRegularFile(root.resolve(".owned-native-directory-import"))) throw new IllegalArgumentException("ownership marker required");
        BufferedImage pixel = new BufferedImage(2, 2, BufferedImage.TYPE_INT_ARGB); pixel.setRGB(0, 0, 0xff2266aa);
        ByteArrayOutputStream encoded = new ByteArrayOutputStream();
        if (!ImageIO.write(pixel, "png", encoded)) throw new AssertionError("host PNG encoder unavailable"); png = encoded.toByteArray();
        Throwable firstFailure = null;
        try {
            scenario("utf8-bom-reference-footnote-html-query-encoded-paths", () -> {
                String body = "\ufeff# 中文\r\n\r\n![引用][pic]\r\n\r\n[pic]: ../images/红%20图.png?rev=1#view\r\n\r\n脚注[^note]\r\n\r\n[^note]: ![脚注](../images/foot.png)\r\n\r\n<div><img SRC='../images/html.png'></div>\r\n\r\n![符号](../images/a%23b%3Fc+e.png?rev=1#view)\r\n![一层](../images/literal%252f.png)\r\n![大小写](../images/Case.PNG)\r\n![表情](../images/📝.png)\r\n![remote](https://example.invalid/not-fetched.png)\r\n";
                imported("utf8-mixed", utf8(body), images("红 图.png", "foot.png", "html.png", "a#b?c+e.png", "literal%2f.png", "Case.PNG", "📝.png"), 7, 1);
            });
            scenario("native-components-preserve-case-and-unicode-identity", () -> {
                // Compare parser components directly: the host filesystem may
                // fold case or Unicode even though Android provider names do not.
                DirectoryImport.Analysis refs = new NativeResources().analyze(utf8("![a](Case.PNG) ![b](case.PNG) ![c](é.png) ![d](é.png)"));
                check(refs.images.size() == 4, "native parser does not merge case or Unicode-distinct names");
                List<String> names = new ArrayList<>(); for (DirectoryImport.Reference ref : refs.images) names.add(ref.components.get(0));
                check(names.equals(Arrays.asList("Case.PNG", "case.PNG", "é.png", "é.png")), "native components retain exact original spelling");
            });
            String legacy = "# 中文\r\n![图](../images/中文.png?rev=1#view)\r\n";
            scenario("utf16le-bom-preserves-raw-bytes", () -> imported("utf16le", withBom(new byte[]{(byte)0xff,(byte)0xfe}, legacy.getBytes(StandardCharsets.UTF_16LE)), images("中文.png"), 1, 0));
            scenario("utf16be-bom-preserves-raw-bytes", () -> imported("utf16be", withBom(new byte[]{(byte)0xfe,(byte)0xff}, legacy.getBytes(StandardCharsets.UTF_16BE)), images("中文.png"), 1, 0));
            scenario("gb18030-preserves-raw-bytes", () -> imported("gb18030", legacy.getBytes(Charset.forName("GB18030")), images("中文.png"), 1, 0));
            scenario("ordinary-prose-code-comments-and-unused-definitions", () -> {
                String body = "# 正文\r\n普通正文路径 ../images/not-an-image.png\r\n`![inline](secret.png)`\r\n\r\n```html\r\n<img src='secret-2.png'>\r\n```\r\n\r\n<!-- <img src='secret-3.png'> -->\r\n\r\n[unused]: not-used.png\r\n";
                imported("ordinary", utf8(body), Collections.emptyMap(), 0, 0);
            });
            scenario("inline-data-is-integral-and-not-misblocked", () -> imported("data", utf8("# 内嵌\n![inline](data:image/png;base64," + Base64.getEncoder().encodeToString(png) + ")\n"), Collections.emptyMap(), 0, 0));
            scenario("html-entities-and-unquoted-source", () -> imported("html", utf8("<img src='../images/a&amp;b.png'>\n<img src=../images/unquoted.png>\n"), images("a&b.png", "unquoted.png"), 2, 0));
            scenario("markdown-image-inside-inline-html-span", () -> imported("html-span", utf8("\ufeff# 中文\r\n\r\n<span>![图](../images/span.png)</span>\r\n"), images("span.png"), 1, 0));
            scenario("raw-html-image-inside-pre-is-a-real-resource", () -> imported("html-pre-image", utf8("\ufeff# 中文\r\n\r\n<pre><img src='../images/raw-pre.png'></pre>\r\n"), images("raw-pre.png"), 1, 0));
            scenario("raw-html-image-inside-code-is-a-real-resource", () -> imported("html-code-image", utf8("# 中文\r\n\r\n<code><img src='../images/raw-code.png'></code>\r\n"), images("raw-code.png"), 1, 0));
            scenario("markdown-image-inside-inline-html-code-is-a-real-resource", () -> imported("html-code-markdown-image", utf8("# 中文\r\n\r\n<code>![图](../images/code-markdown.png)</code>\r\n"), images("code-markdown.png"), 1, 0));
            scenario("markdown-image-inside-inline-html-pre-is-a-real-resource", () -> imported("html-pre-markdown-image", utf8("# 中文\r\n\r\nbefore <pre>![图](../images/pre-markdown.png)</pre> after\r\n"), images("pre-markdown.png"), 1, 0));
            scenario("literal-img-and-pre-block-source-in-backticks-fences-and-escapes-does-not-grant-files", () -> {
                String body = "# 源码示例\r\n\r\n<pre>\r\n![example](missing-pre.png)\r\n</pre>\r\n\r\n`<img src='inline-fake.png'>`\r\n\r\n```html\r\n<img src='fenced-fake.png'>\r\n```\r\n\r\n&lt;img src='escaped-fake.png'&gt;\r\n";
                imported("literal-img-source", utf8(body), Collections.emptyMap(), 0, 0);
            });
            scenario("html-and-pdf-gate-bypass", () -> {
                Fixture fixture = new Fixture("standalone-artifacts", utf8("![x](../images/p.png)\n"), images("p.png"));
                exported(fixture, "copy.html", false); exported(fixture, "copy.pdf", false);
            });
            scenario("malformed-encoding-is-not-zero-images", () -> rejected("bad-encoding", new byte[]{(byte)0xff,(byte)0xfe,0x61}, Collections.emptyMap(), "directory_import_encoding"));
            scenario("html-srcset-fails-closed", () -> rejected("bad-html", utf8("<img srcset='a.png 1x, b.png 2x'>\n"), Collections.emptyMap(), "directory_import_references"));
            scenario("invalid-percent-reference-fails-closed", () -> rejected("bad-percent", utf8("![x](bad%ZZ.png)\n"), Collections.emptyMap(), "directory_import_references"));
            scenario("external-uri-is-not-a-tree-grant", () -> rejected("outside-uri", utf8("![x](content://provider/private.png)\n"), Collections.emptyMap(), "directory_import_scope"));
            scenario("tree-escape-is-rejected", () -> rejected("outside-tree", utf8("![x](../../private.png)\n"), Collections.emptyMap(), "directory_import_scope"));
            scenario("missing-image-never-publishes-body-only-copy", () -> rejected("missing", utf8("![x](../images/missing.png)\n"), Collections.emptyMap(), "directory_import_missing_image"));
            scenario("actual-png-decoder-refuses-corrupt-data", () -> rejected("bad-image", utf8("![x](../images/bad.png)\n"), Collections.singletonMap("images/bad.png", utf8("not a PNG")), "directory_import_invalid_image"));
            scenario("name-and-decoded-image-format-must-agree", () -> rejected("wrong-format", utf8("![x](../images/fake.jpg)\n"), Collections.singletonMap("images/fake.jpg", png), "directory_import_invalid_image"));
            scenario("bounded-lossless-static-webp-imports-with-exact-source-bytes", () -> imported("webp-static", utf8("# 无损图\r\n![图](../images/静态.WEBP)\r\n"), Collections.singletonMap("images/静态.WEBP", staticWebp()), 1, 0));
            scenario("bounded-lossless-animated-webp-imports-all-frames-and-keeps-bytes", () -> imported("webp-animation", utf8("# 无损动画\r\n![图](../images/moving.webp)\r\n"), Collections.singletonMap("images/moving.webp", losslessAnimation()), 1, 0));
            scenario("lossy-webp-safe-one-pixel-header-is-explicitly-unsupported", () -> rejected("webp-lossy", utf8("![图](../images/lossy.webp)\n"), Collections.singletonMap("images/lossy.webp", webpRiff(safeLossyHeader())), "directory_import_unsupported_image"));
            scenario("later-lossy-animation-frame-is-rejected-without-a-partial-import", () -> {
                byte[] mixed = webpRiff(webpExtended(4, 2), webpChunk("ANIM", new byte[6]),
                        webpFrame(2, 2, 0, webpChunk("VP8L", webpLossless(2, 2, 200, 0, 0, 255))),
                        webpFrame(1, 1, 2, safeLossyHeader()));
                rejected("webp-mixed-frames", utf8("![图](../images/mixed.webp)\n"), Collections.singletonMap("images/mixed.webp", mixed), "directory_import_unsupported_image");
            });
            scenario("high-risk-webp-prefixes-fail-before-decoding-and-retain-data", () -> {
                // Both are 1x1 incomplete prefixes from the reviewed Rust
                // tests. Neither contains a large image/entropy-group payload.
                byte[][] prefixes = {new byte[]{0b100}, new byte[]{0b1}};
                for (int at = 0; at < prefixes.length; at++) {
                    byte[] risky = webpRiff(webpChunk("VP8L", webpPrefix(1, 1, prefixes[at])));
                    rejected("webp-unsupported-prefix-" + at, utf8("![图](../images/prefix.webp)\n"), Collections.singletonMap("images/prefix.webp", risky), "directory_import_unsupported_image");
                }
            });
            scenario("cancel-after-real-parse-retains-source-and-draft", () -> {
                Fixture fixture = new Fixture("cancel", utf8("![x](../images/p.png)\n"), images("p.png")); AtomicBoolean allowed = new AtomicBoolean(true);
                NativeResources nativeParser = new NativeResources();
                DirectoryImport.Resources cancelAfterParse = new DirectoryImport.Resources() {
                    public DirectoryImport.Analysis analyze(byte[] source) throws IOException { DirectoryImport.Analysis result = nativeParser.analyze(source); allowed.set(false); return result; }
                    public void validateImage(String name, byte[] source) { throw new AssertionError("cancellation precedes image reads"); }
                };
                fails(() -> fixture.run(cancelAfterParse, allowed::get), "directory_import_cancelled");
                fixture.unpublished(); fixture.unchanged();
            });
            scenario("jni-thread-cancellation-propagates-without-poisoning-next-call", () -> {
                AtomicReference<Throwable> error = new AtomicReference<>();
                Thread task = new Thread(() -> {
                    try {
                        Thread.currentThread().interrupt();
                        fails(() -> reply(NativeKernel.importReferencesJson(utf8("![x](p.png)"))), "directory_import_cancelled");
                        fails(() -> reply(NativeKernel.checkImportImageJson("中文.png", png)), "directory_import_cancelled");
                        fails(() -> reply(NativeKernel.checkImportImageJson("cancel.webp", staticWebp())), "directory_import_cancelled");
                        check(Thread.currentThread().isInterrupted(), "JNI cancellation does not consume the Java interrupt flag");
                    } catch (Throwable failure) { error.set(failure); } finally { Thread.interrupted(); }
                }, "native-directory-cancel-check");
                task.setDaemon(true); task.start(); task.join(5000);
                check(!task.isAlive(), "native cancellation returns within the bounded host check");
                if (error.get() != null) throw new AssertionError("JNI cancellation failed", error.get());
                check(new NativeResources().analyze(utf8("ordinary text")).images.isEmpty(), "canceled native call leaves next parser call usable");
            });
            scenario("parse-error-also-refuses-sealed-markdown-export", () -> {
                Fixture fixture = new Fixture("export-error", utf8("<img srcset='a.png 1x'>\n"), Collections.emptyMap());
                Path exports = Files.createDirectory(fixture.work.resolve("exports"));
                try (ExportStore snapshot = new ExportStore(exports, "copy.md", fixture.body.length)) {
                    snapshot.append(0, Base64.getEncoder().encodeToString(fixture.body)); snapshot.seal(1);
                    fails(() -> snapshot.requireStandalone(new NativeResources()::standalone, () -> true), "directory_import_references");
                    ByteArrayOutputStream retained = new ByteArrayOutputStream(); snapshot.copyTo(retained, () -> true);
                    check(Arrays.equals(retained.toByteArray(), fixture.body), "parser refusal leaves complete sealed export snapshot intact until normal cleanup");
                }
                fixture.unchanged();
            });
        } catch (Throwable failure) { firstFailure = failure; }
        finally {
            JsonObject report = new JsonObject(); report.addProperty("status", firstFailure == null ? "passed" : "first_failure");
            report.addProperty("cases", cases); report.addProperty("checks", checks); report.addProperty("current_case", currentCase);
            report.add("passed_cases", new Gson().toJsonTree(passed));
            // The first passed scenario exercises the entire chain. If library
            // loading or that first scenario failed, do not claim full coverage.
            report.addProperty("real_rust_parser_and_image_decoder", cases > 0); report.addProperty("real_c_jni_and_production_nativekernel", cases > 0);
            report.addProperty("production_directoryimport_and_exportstore", cases > 0); report.addProperty("android_saf_picker_tested", false);
            report.addProperty("readmdapp_json_adapter_tested", false); report.addProperty("app_review_database_tested", false);
            if (firstFailure != null) { report.addProperty("first_failure_type", firstFailure.getClass().getName()); report.addProperty("first_failure_message", firstFailure.getMessage()); }
            Files.write(root.resolve("java-result.json"), new GsonBuilder().setPrettyPrinting().create().toJson(report).getBytes(StandardCharsets.UTF_8));
        }
        if (firstFailure != null) throw new AssertionError("First native directory integration failure: " + currentCase, firstFailure);
        System.out.println("PASS: " + cases + " scenarios / " + checks + " real Rust-JNI-Java import checks (controlled tree, no Android SAF/device claim)");
    }
}
