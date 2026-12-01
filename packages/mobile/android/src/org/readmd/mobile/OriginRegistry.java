package org.readmd.mobile;

import java.io.*;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.file.*;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.*;

/** Native import facts only. No URI, grant, recent-file entry or web registration API. */
final class OriginRegistry {
    interface Identity { String snapshot(Path path) throws IOException; }
    interface Commit { void write(Path file, byte[] bytes) throws IOException; }
    private static final int MAGIC = 0x524d4f31, LIMIT = 2 * 1024 * 1024, MAX_RECORDS = 4096;
    private final Path file, copyRoot;
    private final Identity identity;
    private final Commit commit;
    private static final class Entry {
        final String id, identity;
        Entry(String id, String identity) { this.id = id; this.identity = identity; }
    }

    OriginRegistry(Path file, Path copyRoot, Identity identity) { this(file, copyRoot, identity, OriginRegistry::atomicWrite); }
    OriginRegistry(Path file, Path copyRoot, Identity identity, Commit commit) {
        this.file = file; this.copyRoot = copyRoot; this.identity = identity; this.commit = commit;
    }

    /** Called only after ImportStore has completed the real native copy. Failures never delete that copy. */
    synchronized void registerImportedCopy(Path imported) throws IOException {
        TreeMap<String, Entry> entries = read(); // A damaged history is not permission to reset it.
        Path actual = checkedCopy(imported);
        String fingerprint = identity.snapshot(actual);
        checkedText(fingerprint, 4096);
        if (!entries.containsKey(actual.toString()) && entries.size() >= MAX_RECORDS) throw failure();
        Entry entry = new Entry(UUID.randomUUID().toString(), fingerprint);
        entries.put(actual.toString(), entry);
        byte[] encoded = encode(entries);
        commit.write(file, encoded);
        Entry retained = read().get(actual.toString());
        if (retained == null || !retained.id.equals(entry.id) || !retained.identity.equals(entry.identity)
                || !identity.snapshot(actual).equals(fingerprint)) throw failure();
    }

    /** false means unconfirmed, never original/writable. A lookup cannot repair or register anything. */
    synchronized boolean isRegisteredCopy(String path) {
        try {
            Path actual = checkedCopy(Paths.get(path));
            Entry entry = read().get(actual.toString());
            return entry != null && entry.identity.equals(identity.snapshot(actual));
        } catch (IOException | RuntimeException error) { return false; }
    }

    private Path checkedCopy(Path path) throws IOException {
        checkedText(path.toString(), 32768);
        if (!path.isAbsolute() || !path.normalize().equals(path) || Files.isSymbolicLink(path)) throw failure();
        Path actual = path.toRealPath(), root = copyRoot.toRealPath();
        // Containment validates a registered object. It never classifies a path by its prefix.
        if (!actual.equals(path) || !actual.startsWith(root) || actual.equals(root)
                || !Files.isRegularFile(actual, LinkOption.NOFOLLOW_LINKS)) throw failure();
        return actual;
    }

    private TreeMap<String, Entry> read() throws IOException {
        TreeMap<String, Entry> result = new TreeMap<>();
        BasicFileAttributes attrs;
        try { attrs = Files.readAttributes(file, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS); }
        catch (NoSuchFileException absent) { return result; }
        if (!attrs.isRegularFile() || attrs.isSymbolicLink() || attrs.size() > LIMIT) throw failure();
        byte[] bytes = Files.readAllBytes(file);
        if (bytes.length < 40 || bytes.length > LIMIT) throw failure();
        byte[] body = Arrays.copyOf(bytes, bytes.length - 32);
        if (!MessageDigest.isEqual(digest(body), Arrays.copyOfRange(bytes, body.length, bytes.length))) throw failure();
        try (DataInputStream input = new DataInputStream(new ByteArrayInputStream(body))) {
            if (input.readInt() != MAGIC) throw failure();
            int count = input.readInt();
            if (count < 0 || count > MAX_RECORDS) throw failure();
            for (int i = 0; i < count; i++) {
                String path = input.readUTF(), id = input.readUTF(), snapshot = input.readUTF();
                checkedText(path, 32768); checkedText(snapshot, 4096);
                if (!Paths.get(path).isAbsolute() || !Paths.get(path).normalize().toString().equals(path)
                        || !id.matches("[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}")
                        || result.put(path, new Entry(id, snapshot)) != null) throw failure();
            }
            if (input.available() != 0) throw failure();
        } catch (RuntimeException error) { throw failure(); }
        return result;
    }

    private static byte[] encode(TreeMap<String, Entry> entries) throws IOException {
        ByteArrayOutputStream buffer = new ByteArrayOutputStream();
        try (DataOutputStream out = new DataOutputStream(buffer)) {
            out.writeInt(MAGIC); out.writeInt(entries.size());
            for (Map.Entry<String, Entry> item : entries.entrySet()) {
                out.writeUTF(item.getKey()); out.writeUTF(item.getValue().id); out.writeUTF(item.getValue().identity);
                if (buffer.size() > LIMIT - 32) throw failure();
            }
            out.flush(); byte[] body = buffer.toByteArray(); out.write(digest(body)); out.flush();
            return buffer.toByteArray();
        }
    }

    private static void atomicWrite(Path file, byte[] bytes) throws IOException {
        Files.createDirectories(file.getParent());
        Path stage = Files.createTempFile(file.getParent(), ".origins-", ".part");
        try {
            try (FileChannel output = FileChannel.open(stage, StandardOpenOption.WRITE)) {
                ByteBuffer buffer = ByteBuffer.wrap(bytes);
                while (buffer.hasRemaining()) output.write(buffer);
                output.force(true);
            }
            Files.move(stage, file, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
        } finally { Files.deleteIfExists(stage); }
    }

    private static byte[] digest(byte[] bytes) {
        try { return MessageDigest.getInstance("SHA-256").digest(bytes); }
        catch (NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }
    private static void checkedText(String text, int max) throws IOException {
        if (text == null || text.isEmpty() || text.length() > max || text.indexOf(0) >= 0) throw failure();
    }
    private static IOException failure() { return new IOException("无法持久确认副本来源；已完成的导入数据仍保留，请检查存储后重试"); }
}
