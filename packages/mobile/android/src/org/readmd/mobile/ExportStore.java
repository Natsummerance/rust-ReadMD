package org.readmd.mobile;

import java.io.IOException;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Base64;
import java.util.Locale;
import java.util.function.BooleanSupplier;

/** One bounded private export snapshot, never a path supplied by JavaScript. */
final class ExportStore implements AutoCloseable {
    interface StandaloneCheck { void verify(byte[] source) throws IOException; }
    static final long MAX_BYTES = 32L * 1024 * 1024;
    static final int CHUNK_BYTES = 32 * 1024;
    static final int MAX_ENCODED_CHUNK = ((CHUNK_BYTES + 2) / 3) * 4;
    final String name;
    private final Path partial;
    private final long expected;
    private OutputStream output;
    private long received;
    private int sequence;
    private boolean sealed;
    private final MessageDigest digest = sha256();
    private byte[] sealedDigest;

    ExportStore(Path directory, String name, long expected) throws IOException {
        this.name = checkedName(name);
        if (expected < 0 || expected > MAX_BYTES) throw new IOException("文件超过 32 MiB 另存上限");
        this.expected = expected;
        Files.createDirectories(directory);
        partial = Files.createTempFile(directory, "save-", ".part");
        try { output = Files.newOutputStream(partial, StandardOpenOption.WRITE); }
        catch (IOException error) { Files.deleteIfExists(partial); throw error; }
    }

    static String checkedName(String name) throws IOException {
        if (name == null || name.isEmpty() || name.length() > 180 || name.startsWith(".")
                || name.indexOf('/') >= 0 || name.indexOf('\\') >= 0
                || name.codePoints().anyMatch(Character::isISOControl)
                || !name.toLowerCase(Locale.ROOT).matches(".+\\.(md|markdown|mdown|mkd|mdx|txt|pdf|html|htm|epub|zip|docx|pptx)")) {
            throw new IOException("另存文件名无效，只支持 Markdown、TXT、PDF、HTML、EPUB、ZIP、DOCX 和 PPTX 文件");
        }
        return name;
    }

    static String mimeType(String name) throws IOException {
        String lower = checkedName(name).toLowerCase(Locale.ROOT);
        if (lower.endsWith(".pdf")) return "application/pdf";
        if (lower.endsWith(".epub")) return "application/epub+zip";
        if (lower.endsWith(".zip")) return "application/zip";
        if (lower.endsWith(".docx")) return "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
        if (lower.endsWith(".pptx")) return "application/vnd.openxmlformats-officedocument.presentationml.presentation";
        if (lower.endsWith(".html") || lower.endsWith(".htm")) return "text/html";
        return lower.endsWith(".txt") ? "text/plain" : "text/markdown";
    }

    void append(int index, String encoded) throws IOException {
        if (sealed || output == null || index != sequence || encoded == null || encoded.isEmpty()
                || encoded.length() > MAX_ENCODED_CHUNK) throw new IOException("另存数据顺序或大小无效");
        byte[] bytes;
        try { bytes = Base64.getDecoder().decode(encoded); }
        catch (IllegalArgumentException error) { throw new IOException("另存数据无效"); }
        if (bytes.length == 0 || bytes.length > CHUNK_BYTES || received + bytes.length > expected) {
            throw new IOException("另存数据大小不符");
        }
        output.write(bytes);
        digest.update(bytes);
        received += bytes.length;
        sequence++;
    }

    void seal(int chunks) throws IOException {
        if (sealed || output == null || chunks != sequence || received != expected) {
            throw new IOException("另存数据未完整传输");
        }
        output.close(); output = null; sealedDigest = digest.digest(); sealed = true;
    }

    /** A bare Markdown/TXT artifact cannot transport relative image files.
     * Inspect only this sealed native snapshot, never a JS path or current editor.
     * HTML/PDF/EPUB/ZIP/DOCX/PPTX are frozen artifacts and do not use this Markdown gate.
     * In particular, ZIP is opaque bytes here, never an archive to extract. */
    void requireStandalone(StandaloneCheck check, BooleanSupplier permitted) throws IOException {
        if (!sealed) throw new IOException("另存数据未完整传输");
        if (!permitted.getAsBoolean()) throw new IOException("另存任务已取消");
        String type = mimeType(name);
        if ("application/pdf".equals(type) || "text/html".equals(type)
                || "application/epub+zip".equals(type) || "application/zip".equals(type)
                || "application/vnd.openxmlformats-officedocument.wordprocessingml.document".equals(type)
                || "application/vnd.openxmlformats-officedocument.presentationml.presentation".equals(type)) return;
        ByteArrayOutputStream captured = new ByteArrayOutputStream();
        MessageDigest actual = sha256();
        try (InputStream input = Files.newInputStream(partial)) {
            byte[] buffer = new byte[CHUNK_BYTES]; long total = 0;
            for (int length; (length = input.read(buffer)) != -1;) {
                if (!permitted.getAsBoolean()) throw new IOException("另存任务已取消");
                total += length;
                if (total > expected) throw new IOException("另存数据大小不符");
                actual.update(buffer, 0, length); captured.write(buffer, 0, length);
            }
            if (!permitted.getAsBoolean() || total != expected || !MessageDigest.isEqual(actual.digest(), sealedDigest))
                throw new IOException("另存数据核验失败");
        }
        check.verify(captured.toByteArray());
        if (!permitted.getAsBoolean()) throw new IOException("另存任务已取消");
    }

    void copyTo(OutputStream target, BooleanSupplier permitted) throws IOException {
        if (!sealed) throw new IOException("另存数据未完整传输");
        try (InputStream input = Files.newInputStream(partial)) {
            byte[] buffer = new byte[CHUNK_BYTES];
            long copied = 0;
            for (int size; (size = input.read(buffer)) != -1;) {
                if (!permitted.getAsBoolean()) throw new IOException("另存任务已取消");
                copied += size;
                if (copied > expected) throw new IOException("另存数据大小不符");
                target.write(buffer, 0, size);
            }
            if (!permitted.getAsBoolean() || copied != expected) throw new IOException("另存任务未完成");
            target.flush();
        }
    }

    void verify(InputStream source, BooleanSupplier permitted) throws IOException {
        if (!sealed || source == null) throw new IOException("无法回读确认另存文件，请检查所选位置；草稿仍保留");
        MessageDigest actual = sha256();
        byte[] buffer = new byte[CHUNK_BYTES];
        long total = 0;
        for (int size; (size = source.read(buffer)) != -1;) {
            if (!permitted.getAsBoolean()) throw new IOException("另存任务已取消");
            total += size;
            if (total > expected) throw new IOException("另存回读验证失败，请检查所选位置；草稿仍保留");
            actual.update(buffer, 0, size);
        }
        if (!permitted.getAsBoolean() || total != expected || !MessageDigest.isEqual(sealedDigest, actual.digest())) {
            throw new IOException("另存回读验证失败，请检查所选位置；草稿仍保留");
        }
    }

    private static MessageDigest sha256() {
        try { return MessageDigest.getInstance("SHA-256"); }
        catch (NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }

    @Override public void close() throws IOException {
        try { if (output != null) output.close(); }
        finally { output = null; Files.deleteIfExists(partial); }
    }

    /** Only called once before the process starts accepting exports, not on activity recreation. */
    static void cleanStale(Path directory) throws IOException {
        if (!Files.isDirectory(directory, LinkOption.NOFOLLOW_LINKS)) return;
        try (DirectoryStream<Path> files = Files.newDirectoryStream(directory, "save-*.part")) {
            for (Path file : files) if (Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS)) Files.deleteIfExists(file);
        }
    }
}
