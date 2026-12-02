package org.readmd.mobile;

import java.io.*;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.file.*;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.*;
import java.util.function.BooleanSupplier;
import java.util.concurrent.SynchronousQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.RejectedExecutionException;
import java.util.stream.Stream;

/** Complete app-owned snapshots of one explicitly selected document subtree.
 * Source IDs are opaque provider objects; they are never filesystem paths.
 * This class has no provider write, source registration or original-save API. */
final class DirectoryImport {
    /** One external-provider operation, with no waiting queue. A provider that
     * ignores cancellation cannot exhaust threads or block the app worker. */
    static final class IO implements AutoCloseable {
        private final ThreadPoolExecutor executor;
        IO(String name) {
            executor = new ThreadPoolExecutor(1, 1, 30, TimeUnit.SECONDS, new SynchronousQueue<>(), runnable -> {
                Thread thread = new Thread(runnable, name); thread.setDaemon(true); return thread;
            });
            executor.allowCoreThreadTimeOut(true);
        }
        boolean tryExecute(Runnable action) {
            try { executor.execute(action); return true; }
            catch (RejectedExecutionException busy) { return false; }
        }
        @Override public void close() { executor.shutdownNow(); }
    }
    static final int MAX_CHILDREN = 512, MAX_DEPTH = 16, MAX_IMAGES = 64;
    static final long MAX_TOTAL_BYTES = 32L * 1024 * 1024, MAX_IMAGE_BYTES = 8L * 1024 * 1024;
    private static final String MANIFEST = ".readmd-import-bundle-v1";
    private static final int MAGIC = 0x524d4431;

    static final class Entry {
        final String id, name;
        final boolean directory;
        final long size;
        Entry(String id, String name, boolean directory, long size) {
            this.id = id; this.name = name; this.directory = directory; this.size = size;
        }
    }
    interface Tree {
        String root();
        List<Entry> children(String parent) throws IOException;
        InputStream open(String id) throws IOException;
    }
    static final class Reference {
        final List<String> components;
        Reference(List<String> components) { this.components = new ArrayList<>(components); }
    }
    static final class Analysis {
        final List<Reference> images;
        final int remoteImages;
        Analysis(List<Reference> images, int remoteImages) { this.images = images; this.remoteImages = remoteImages; }
    }
    interface Resources {
        Analysis analyze(byte[] markdown) throws IOException;
        void validateImage(String name, byte[] bytes) throws IOException;
    }
    static final class Result {
        final Path document;
        final int images, remoteImages;
        final boolean originConfirmed;
        Result(Path document, int images, int remoteImages, boolean originConfirmed) {
            this.document = document; this.images = images; this.remoteImages = remoteImages; this.originConfirmed = originConfirmed;
        }
    }
    static final class RecoveryPage {
        final List<Result> copies;
        final boolean more;
        RecoveryPage(List<Result> copies, boolean more) { this.copies = copies; this.more = more; }
    }
    /** A live private-directory cursor keeps every page reachable without an
     * unbounded scan or an arbitrary permanent 100-copy truncation. */
    static final class RecoveryCursor implements AutoCloseable {
        private final DirectoryStream<Path> stream;
        private final Iterator<Path> entries;
        private boolean closed;
        RecoveryCursor(Path imports) throws IOException {
            if (!Files.isDirectory(imports, LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(imports)) {
                stream = null; entries = Collections.<Path>emptyList().iterator();
            } else { stream = Files.newDirectoryStream(imports); entries = stream.iterator(); }
        }
        RecoveryPage next(OriginRegistry origins, BooleanSupplier permitted) throws IOException {
            List<Result> results = new ArrayList<>();
            if (closed) return new RecoveryPage(results, false);
            int scanned = 0;
            try {
                while (entries.hasNext() && scanned < 4096 && results.size() < 100) {
                    allowed(permitted); Path folder = entries.next(); scanned++;
                    if (!folder.getFileName().toString().matches("[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}")
                            || !Files.isDirectory(folder, LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(folder)) continue;
                    try { results.add(readManifest(folder, origins)); } catch (IOException | RuntimeException ignored) { /* Retain damaged data, without certifying it. */ }
                }
                allowed(permitted); return new RecoveryPage(results, entries.hasNext());
            } catch (DirectoryIteratorException failure) { throw DirectoryImport.failure("directory_import_unavailable"); }
        }
        @Override public void close() throws IOException { if (!closed) { closed = true; if (stream != null) stream.close(); } }
    }
    private static final class Captured {
        final List<String> path;
        final String id;
        final byte[] bytes, hash;
        Captured(List<String> path, String id, byte[] bytes) {
            this.path = path; this.id = id; this.bytes = bytes; this.hash = digest(bytes);
        }
    }
    private DirectoryImport() {}

    static void segment(String value) throws IOException {
        if (!supportedSegment(value)) throw failure("directory_import_scope");
    }
    static boolean supportedSegment(String value) {
        return !(value == null || value.isEmpty() || value.length() > 180 || value.equals(".") || value.equals("..")
                || value.indexOf('/') >= 0 || value.indexOf('\\') >= 0 || value.indexOf(':') >= 0
                || value.codePoints().anyMatch(Character::isISOControl));
    }
    static List<String> relativePath(List<String> parent, Reference reference) throws IOException {
        List<String> path = new ArrayList<>(parent);
        if (reference == null || reference.components == null || reference.components.isEmpty()) throw failure("directory_import_scope");
        for (String part : reference.components) {
            if (".".equals(part)) continue;
            if ("..".equals(part)) {
                if (path.isEmpty()) throw failure("directory_import_scope");
                path.remove(path.size() - 1);
            } else { segment(part); path.add(part); }
            if (path.size() > MAX_DEPTH) throw failure("directory_import_budget");
        }
        if (path.isEmpty()) throw failure("directory_import_scope");
        return path;
    }
    private static void allowed(BooleanSupplier permitted) throws IOException {
        if (!permitted.getAsBoolean() || Thread.currentThread().isInterrupted()) throw failure("directory_import_cancelled");
    }
    private static Entry locate(Tree tree, List<String> path, BooleanSupplier permitted) throws IOException {
        if (path.isEmpty() || path.size() > MAX_DEPTH) throw failure("directory_import_scope");
        String parent = tree.root(); Set<String> visited = new HashSet<>(); visited.add(parent);
        Entry current = null;
        for (int at = 0; at < path.size(); at++) {
            allowed(permitted); segment(path.get(at)); List<Entry> children = tree.children(parent);
            if (children == null || children.size() > MAX_CHILDREN) throw failure("directory_import_budget");
            current = null; Set<String> names = new HashSet<>(), ids = new HashSet<>();
            for (Entry child : children) {
                if (child == null || child.name == null || child.id == null || child.id.isEmpty() || child.id.length() > 32768 || child.id.indexOf(0) >= 0
                        || !names.add(child.name) || !ids.add(child.id)) throw failure("directory_import_ambiguous");
                // Unsupported, unrelated sibling names grant no access and do
                // not make an otherwise ordinary folder unusable. Ambiguity
                // and the full unfiltered child budget still fail closed.
                if (child.name.equals(path.get(at))) current = child;
            }
            if (current == null) throw failure("directory_import_missing_image");
            if (!visited.add(current.id)) throw failure("directory_import_scope");
            if (at + 1 < path.size() && !current.directory) throw failure("directory_import_scope");
            parent = current.id;
        }
        if (current == null || current.directory) throw failure("directory_import_scope");
        return current;
    }
    private static byte[] read(Tree tree, Entry entry, long limit, BooleanSupplier permitted) throws IOException {
        allowed(permitted);
        if (entry.size > limit) throw failure("directory_import_budget");
        try (InputStream input = tree.open(entry.id); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            if (input == null) throw failure("directory_import_unavailable");
            byte[] buffer = new byte[32768]; long total = 0;
            for (int length; (length = input.read(buffer)) != -1;) {
                allowed(permitted); if (length == 0) continue;
                total += length; if (total > limit) throw failure("directory_import_budget");
                out.write(buffer, 0, length);
            }
            return out.toByteArray();
        }
    }
    private static Path privatePath(Path root, List<String> components, boolean createParents) throws IOException {
        Path path = root;
        for (int at = 0; at < components.size(); at++) {
            segment(components.get(at)); path = path.resolve(components.get(at));
            if (at + 1 < components.size()) {
                if (createParents && !Files.exists(path, LinkOption.NOFOLLOW_LINKS)) Files.createDirectory(path);
                if (!Files.isDirectory(path, LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(path)) throw failure("directory_import_scope");
            }
        }
        if (!path.normalize().startsWith(root) || Files.isSymbolicLink(path)) throw failure("directory_import_scope");
        return path;
    }
    private static void write(Path stage, Captured captured) throws IOException {
        Path file = privatePath(stage, captured.path, true);
        try (FileChannel out = FileChannel.open(file, StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE, LinkOption.NOFOLLOW_LINKS)) {
            ByteBuffer input = ByteBuffer.wrap(captured.bytes);
            while (input.hasRemaining()) out.write(input);
            out.force(true);
        }
        if (!MessageDigest.isEqual(captured.hash, digest(Files.readAllBytes(file)))) throw failure("directory_import_readback");
    }

    static Result importDocument(Tree tree, List<String> documentPath, String selectedId, Path imports,
                                 OriginRegistry origins, Resources resources, BooleanSupplier permitted) throws IOException {
        allowed(permitted); Entry document = locate(tree, documentPath, permitted);
        ImportStore.checkedName(document.name);
        if (!document.id.equals(selectedId)) throw failure("directory_import_changed");
        byte[] source = read(tree, document, MAX_TOTAL_BYTES, permitted);
        Analysis analysis = resources.analyze(source);
        if (analysis == null || analysis.images == null || analysis.images.size() > MAX_IMAGES || analysis.remoteImages < 0)
            throw failure("directory_import_budget");
        List<Captured> captured = new ArrayList<>(); captured.add(new Captured(new ArrayList<>(documentPath), document.id, source));
        List<String> parent = documentPath.subList(0, documentPath.size() - 1);
        Set<List<String>> paths = new HashSet<>(); paths.add(new ArrayList<>(documentPath));
        long total = source.length;
        for (Reference reference : analysis.images) {
            List<String> path = relativePath(parent, reference);
            if (path.equals(documentPath)) throw failure("directory_import_scope");
            if (!paths.add(path)) continue;
            Entry image = locate(tree, path, permitted);
            byte[] bytes = read(tree, image, Math.min(MAX_IMAGE_BYTES, MAX_TOTAL_BYTES - total), permitted);
            resources.validateImage(image.name, bytes); total += bytes.length;
            if (total > MAX_TOTAL_BYTES) throw failure("directory_import_budget");
            captured.add(new Captured(path, image.id, bytes));
        }
        allowed(permitted); Files.createDirectories(imports);
        if (!Files.isDirectory(imports, LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(imports)) throw failure("directory_import_scope");
        Path realRoot = imports.toRealPath(); String nonce = UUID.randomUUID().toString();
        Path stage = realRoot.resolve(".import-" + nonce), target = realRoot.resolve(nonce);
        Files.createDirectory(stage); boolean published = false;
        try {
            for (Captured item : captured) { allowed(permitted); write(stage, item); }
            // Re-resolve only selected/referenced nodes; never enumerate a sibling
            // outside the user-selected root, and never reread a web-nominated URI.
            for (Captured item : captured) {
                Entry current = locate(tree, item.path, permitted);
                if (!current.id.equals(item.id) || !MessageDigest.isEqual(item.hash,
                        digest(read(tree, current, item == captured.get(0) ? MAX_TOTAL_BYTES : MAX_IMAGE_BYTES, permitted))))
                    throw failure("directory_import_changed");
            }
            writeManifest(stage, captured, analysis.remoteImages); allowed(permitted);
            Files.move(stage, target, StandardCopyOption.ATOMIC_MOVE); published = true;
            Path completed = privatePath(target, documentPath, false).toRealPath();
            allowed(permitted);
            boolean confirmed = true;
            try { origins.registerImportedCopy(completed); }
            catch (IOException | RuntimeException metadataFailure) { confirmed = false; }
            // A completed copy survives registry failure or late cancellation.
            // Recoveries verify this private manifest but never register origins.
            return new Result(completed, captured.size() - 1, analysis.remoteImages, confirmed);
        } finally { if (!published) removeOwnStage(stage); }
    }

    private static void writeManifest(Path stage, List<Captured> files, int remoteImages) throws IOException {
        ByteArrayOutputStream body = new ByteArrayOutputStream();
        try (DataOutputStream out = new DataOutputStream(body)) {
            out.writeInt(MAGIC); out.writeInt(remoteImages); out.writeInt(files.size());
            for (Captured file : files) {
                out.writeInt(file.path.size()); for (String part : file.path) out.writeUTF(part);
                out.writeLong(file.bytes.length); out.write(file.hash);
            }
        }
        byte[] encoded = body.toByteArray();
        try (FileChannel out = FileChannel.open(stage.resolve(MANIFEST), StandardOpenOption.CREATE_NEW, StandardOpenOption.WRITE)) {
            for (byte[] bytes : new byte[][] {encoded, digest(encoded)}) {
                ByteBuffer buffer = ByteBuffer.wrap(bytes); while (buffer.hasRemaining()) out.write(buffer);
            }
            out.force(true);
        }
    }
    static List<Result> recoveries(Path imports, OriginRegistry origins) throws IOException {
        try (RecoveryCursor cursor = new RecoveryCursor(imports)) { return cursor.next(origins, () -> true).copies; }
    }
    private static Result readManifest(Path folder, OriginRegistry origins) throws IOException {
        Path manifest = folder.resolve(MANIFEST);
        if (!Files.isRegularFile(manifest, LinkOption.NOFOLLOW_LINKS) || Files.isSymbolicLink(manifest)
                || Files.size(manifest) > 256 * 1024) throw failure("directory_import_readback");
        byte[] all = Files.readAllBytes(manifest);
        if (all.length < 44) throw failure("directory_import_readback");
        byte[] body = Arrays.copyOf(all, all.length - 32);
        if (!MessageDigest.isEqual(digest(body), Arrays.copyOfRange(all, body.length, all.length))) throw failure("directory_import_readback");
        Path document = null; int count, remote; long total = 0; Set<Path> seen = new HashSet<>();
        try (DataInputStream in = new DataInputStream(new ByteArrayInputStream(body))) {
            if (in.readInt() != MAGIC) throw failure("directory_import_readback");
            remote = in.readInt(); count = in.readInt();
            if (remote < 0 || count < 1 || count > MAX_IMAGES + 1) throw failure("directory_import_budget");
            for (int at = 0; at < count; at++) {
                int depth = in.readInt(); if (depth < 1 || depth > MAX_DEPTH) throw failure("directory_import_scope");
                List<String> parts = new ArrayList<>(); for (int i = 0; i < depth; i++) parts.add(in.readUTF());
                long size = in.readLong(); byte[] hash = new byte[32]; in.readFully(hash);
                if (size < 0 || size > (at == 0 ? MAX_TOTAL_BYTES : MAX_IMAGE_BYTES) || (total += size) > MAX_TOTAL_BYTES) throw failure("directory_import_budget");
                Path file = privatePath(folder, parts, false);
                if (!seen.add(file) || !Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS) || Files.size(file) != size
                        || !MessageDigest.isEqual(hash, digest(Files.readAllBytes(file)))) throw failure("directory_import_readback");
                if (at == 0) { ImportStore.checkedName(file.getFileName().toString()); document = file; }
            }
            if (in.available() != 0) throw failure("directory_import_readback");
        }
        return new Result(document.toRealPath(), count - 1, remote, origins.isRegisteredCopy(document.toString()));
    }
    private static void removeOwnStage(Path stage) throws IOException {
        if (!Files.exists(stage, LinkOption.NOFOLLOW_LINKS)) return;
        try (Stream<Path> files = Files.walk(stage)) {
            for (Path file : (Iterable<Path>)files.sorted(Comparator.reverseOrder())::iterator) Files.deleteIfExists(file);
        }
    }
    private static byte[] digest(byte[] bytes) {
        try { return MessageDigest.getInstance("SHA-256").digest(bytes); }
        catch (NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }
    static IOException failure(String code) { return new IOException(code); }
}
