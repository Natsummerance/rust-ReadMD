package org.readmd.mobile;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.TimeUnit;
import java.util.function.BooleanSupplier;
import java.util.stream.Stream;

/** Host files + controlled read-only tree adapter. Not an Android SAF/device claim.
 * The real Rust reference parser/decoder has its separate native tests. */
public final class DirectoryImportCheck {
    private static int checks;
    private static void check(boolean value, String message) { if (!value) throw new AssertionError(message); checks++; }
    private interface IO { void run() throws Exception; }
    private static void fails(IO action, String code) throws Exception {
        try { action.run(); throw new AssertionError("accepted " + code); }
        catch (IOException expected) { check(expected.getMessage().equals(code), "expected " + code + ", got " + expected.getMessage()); }
    }
    private static final byte[] PNG = Base64.getDecoder().decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aXioAAAAASUVORK5CYII=");
    private static final byte[] BODY = ("\ufeff# 中文\r\n\r\n![图](../images/红%20图.png)\r\n").getBytes(StandardCharsets.UTF_8);
    private static DirectoryImport.Reference ref(String... parts) { return new DirectoryImport.Reference(Arrays.asList(parts)); }
    private static class Tree implements DirectoryImport.Tree {
        final Map<String, List<DirectoryImport.Entry>> folders = new HashMap<>();
        final Map<String, byte[]> files = new HashMap<>();
        final List<String> reads = new ArrayList<>();
        Tree() {
            folders.put("root", Arrays.asList(new DirectoryImport.Entry("docs", "docs", true, -1), new DirectoryImport.Entry("images", "images", true, -1)));
            folders.put("docs", Arrays.asList(new DirectoryImport.Entry("md", "Note.md", false, BODY.length)));
            folders.put("images", Arrays.asList(new DirectoryImport.Entry("png", "红 图.png", false, PNG.length)));
            files.put("md", BODY); files.put("png", PNG);
        }
        public String root() { return "root"; }
        public List<DirectoryImport.Entry> children(String id) throws IOException {
            if (!folders.containsKey(id)) throw new IOException("directory_import_scope");
            return folders.get(id);
        }
        public InputStream open(String id) throws IOException {
            reads.add(id); if (!files.containsKey(id)) throw new IOException("directory_import_scope");
            return new ByteArrayInputStream(files.get(id));
        }
    }
    private static DirectoryImport.Resources resources(DirectoryImport.Reference... references) {
        return new DirectoryImport.Resources() {
            public DirectoryImport.Analysis analyze(byte[] source) { return new DirectoryImport.Analysis(Arrays.asList(references), 0); }
            public void validateImage(String name, byte[] bytes) throws IOException {
                if (!name.endsWith(".png") || !Arrays.equals(bytes, PNG)) throw new IOException("directory_import_invalid_image");
            }
        };
    }
    private static String identity(Path path) throws IOException {
        try { return Files.readAttributes(path, "basic:fileKey,lastModifiedTime,size", LinkOption.NOFOLLOW_LINKS)
                + ":" + Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(path))); }
        catch (java.security.NoSuchAlgorithmException failure) { throw new AssertionError(failure); }
    }
    private static DirectoryImport.Result run(Tree tree, Path imports, OriginRegistry registry, DirectoryImport.Resources parser,
                                               BooleanSupplier permitted) throws IOException {
        return DirectoryImport.importDocument(tree, Arrays.asList("docs", "Note.md"), "md", imports, registry, parser, permitted);
    }
    private static long entries(Path root) throws IOException { try (Stream<Path> files = Files.list(root)) { return files.count(); } }
    public static void main(String[] args) throws Exception {
        if (args.length != 1) throw new IllegalArgumentException("explicit owned test directory required");
        Path work = Files.createTempDirectory(Paths.get(args[0]), "directory-import-");
        try {
            Path imports = Files.createDirectory(work.resolve("imports")), metadata = work.resolve("private/origins.bin");
            OriginRegistry registry = new OriginRegistry(metadata, imports, DirectoryImportCheck::identity);
            Tree tree = new Tree();
            DirectoryImport.Result good = run(tree, imports, registry, resources(ref("..", "images", "红 图.png"), ref("..", "images", ".", "红 图.png")), () -> true);
            check(good.originConfirmed && good.images == 1, "complete unique resource copy registered once");
            check(Arrays.equals(Files.readAllBytes(good.document), BODY), "UTF-8 BOM/CRLF/Chinese source bytes unchanged");
            Path bundle = good.document.getParent().getParent();
            check(Arrays.equals(Files.readAllBytes(bundle.resolve("images/红 图.png")), PNG), "relative image keeps original layout and exact bytes");
            check(registry.isRegisteredCopy(good.document.toString()), "registered completed copy has confirmed provenance");
            check(tree.reads.equals(Arrays.asList("md", "png", "md", "png")), "only selected/referenced nodes are read and rechecked");
            check(DirectoryImport.recoveries(imports, registry).size() == 1, "completed bundle has verified reopen/recovery entry");
            Tree unrelated = new Tree();
            unrelated.folders.put("docs", Arrays.asList(new DirectoryImport.Entry("odd", "other:notes.bin", false, -1),
                    new DirectoryImport.Entry("long", String.join("", Collections.nCopies(181, "x")), false, -1),
                    new DirectoryImport.Entry("md", "Note.md", false, BODY.length)));
            check(run(unrelated, imports, registry, resources(ref("..", "images", "红 图.png")), () -> true).images == 1,
                    "unrelated unsupported sibling names do not block the selected document");
            check(!unrelated.reads.contains("odd") && !unrelated.reads.contains("long"), "ignored siblings are never opened");

            Path bad = Files.createDirectory(work.resolve("rejected"));
            OriginRegistry rejectedOrigins = new OriginRegistry(work.resolve("bad-origin.bin"), bad, DirectoryImportCheck::identity);
            fails(() -> run(new Tree(), bad, rejectedOrigins, resources(ref("..", "..", "private.png")), () -> true), "directory_import_scope");
            fails(() -> run(new Tree(), bad, rejectedOrigins, resources(ref("/absolute.png")), () -> true), "directory_import_scope");
            fails(() -> run(new Tree(), bad, rejectedOrigins, resources(ref("..", "images", "evil\\name.png")), () -> true), "directory_import_scope");
            fails(() -> run(new Tree(), bad, rejectedOrigins, resources(ref("..", "images", "missing.png")), () -> true), "directory_import_missing_image");
            fails(() -> DirectoryImport.importDocument(new Tree(), Arrays.asList("docs", "Note.md"), "web-forged-id", bad, rejectedOrigins, resources(), () -> true), "directory_import_changed");
            Tree duplicates = new Tree(); duplicates.folders.put("images", Arrays.asList(new DirectoryImport.Entry("a", "红 图.png", false, 1), new DirectoryImport.Entry("b", "红 图.png", false, 1)));
            fails(() -> run(duplicates, bad, rejectedOrigins, resources(ref("..", "images", "红 图.png")), () -> true), "directory_import_ambiguous");
            Tree cyclic = new Tree(); cyclic.folders.put("docs", Arrays.asList(new DirectoryImport.Entry("root", "Note.md", false, 1)));
            fails(() -> run(cyclic, bad, rejectedOrigins, resources(), () -> true), "directory_import_scope");
            Tree duplicateIgnored = new Tree(); duplicateIgnored.folders.put("docs", Arrays.asList(
                    new DirectoryImport.Entry("a", "odd:name", false, 0), new DirectoryImport.Entry("b", "odd:name", false, 0),
                    new DirectoryImport.Entry("md", "Note.md", false, BODY.length)));
            fails(() -> run(duplicateIgnored, bad, rejectedOrigins, resources(), () -> true), "directory_import_ambiguous");
            Tree idAlias = new Tree(); idAlias.folders.put("docs", Arrays.asList(
                    new DirectoryImport.Entry("md", "odd:name", false, 0), new DirectoryImport.Entry("md", "Note.md", false, BODY.length)));
            fails(() -> run(idAlias, bad, rejectedOrigins, resources(), () -> true), "directory_import_ambiguous");
            Tree budget = new Tree(); ArrayList<DirectoryImport.Entry> excessive = new ArrayList<>();
            for (int i = 0; i <= DirectoryImport.MAX_CHILDREN; i++) excessive.add(new DirectoryImport.Entry("odd" + i, "odd:" + i, false, 0));
            budget.folders.put("docs", excessive);
            fails(() -> run(budget, bad, rejectedOrigins, resources(), () -> true), "directory_import_budget");
            Tree invalid = new Tree(); invalid.files.put("png", "not a PNG".getBytes(StandardCharsets.UTF_8));
            fails(() -> run(invalid, bad, rejectedOrigins, resources(ref("..", "images", "红 图.png")), () -> true), "directory_import_invalid_image");
            Tree large = new Tree(); large.folders.put("images", Arrays.asList(new DirectoryImport.Entry("png", "红 图.png", false, DirectoryImport.MAX_IMAGE_BYTES + 1)));
            fails(() -> run(large, bad, rejectedOrigins, resources(ref("..", "images", "红 图.png")), () -> true), "directory_import_budget");
            fails(() -> run(new Tree(), bad, rejectedOrigins, resources(), () -> false), "directory_import_cancelled");
            fails(() -> run(new Tree(), bad, rejectedOrigins, new DirectoryImport.Resources() {
                public DirectoryImport.Analysis analyze(byte[] source) throws IOException { throw new IOException("directory_import_analysis_failed"); }
                public void validateImage(String name, byte[] bytes) { throw new AssertionError("no images after parser failure"); }
            }, () -> true), "directory_import_analysis_failed");
            AtomicBoolean permitted = new AtomicBoolean(true);
            fails(() -> run(new Tree(), bad, rejectedOrigins, new DirectoryImport.Resources() {
                public DirectoryImport.Analysis analyze(byte[] source) { permitted.set(false); return new DirectoryImport.Analysis(Collections.emptyList(), 0); }
                public void validateImage(String name, byte[] bytes) { throw new AssertionError("no images after cancel"); }
            }, permitted::get), "directory_import_cancelled");
            Tree changing = new Tree() {
                @Override public InputStream open(String id) throws IOException {
                    if (id.equals("md") && reads.contains("md")) files.put("md", "changed after selection".getBytes(StandardCharsets.UTF_8));
                    return super.open(id);
                }
            };
            fails(() -> run(changing, bad, rejectedOrigins, resources(ref("..", "images", "红 图.png")), () -> true), "directory_import_changed");
            check(entries(bad) == 0, "failed/cancelled import publishes no partial folder");
            check(!Files.exists(work.resolve("bad-origin.bin")), "rejected imports never create origin facts");

            Path retained = Files.createDirectory(work.resolve("retained"));
            OriginRegistry failCommit = new OriginRegistry(work.resolve("failed/origins.bin"), retained, DirectoryImportCheck::identity,
                    (path, data) -> { throw new IOException("disk full"); });
            DirectoryImport.Result unconfirmed = run(new Tree(), retained, failCommit, resources(ref("..", "images", "红 图.png")), () -> true);
            check(!unconfirmed.originConfirmed && Files.isRegularFile(unconfirmed.document), "registry failure retains complete data without confirming provenance");
            List<DirectoryImport.Result> recovered = DirectoryImport.recoveries(retained, failCommit);
            check(recovered.size() == 1 && !recovered.get(0).originConfirmed, "retained import can be recovered but recovery never registers it");
            check(!Files.exists(work.resolve("failed/origins.bin")), "recovery does not invent registry bytes");
            Path paged = Files.createDirectory(work.resolve("paged"));
            for (int i = 0; i < 101; i++) {
                Path copy = Files.createDirectory(paged.resolve(UUID.randomUUID().toString()));
                try (Stream<Path> paths = Files.walk(bundle)) {
                    for (Path source : (Iterable<Path>)paths::iterator) {
                        if (source.equals(bundle)) continue;
                        Path destination = copy.resolve(bundle.relativize(source));
                        if (Files.isDirectory(source)) Files.createDirectory(destination); else Files.copy(source, destination);
                    }
                }
            }
            try (DirectoryImport.RecoveryCursor cursor = new DirectoryImport.RecoveryCursor(paged)) {
                DirectoryImport.RecoveryPage first = cursor.next(failCommit, () -> true), next = cursor.next(failCommit, () -> true);
                check(first.copies.size() == 100 && first.more, "recovery page retains a bounded next-page cursor");
                check(next.copies.size() == 1 && !next.more, "the 101st complete copy remains reachable");
                Set<Path> documents = new HashSet<>();
                for (DirectoryImport.Result copy : first.copies) documents.add(copy.document);
                for (DirectoryImport.Result copy : next.copies) documents.add(copy.document);
                check(documents.size() == 101, "pagination neither duplicates nor silently truncates complete copies");
            }
            byte[] before = Files.readAllBytes(unconfirmed.document);
            Path manifest = unconfirmed.document.getParent().getParent().resolve(".readmd-import-bundle-v1");
            byte[] corrupt = Files.readAllBytes(manifest); corrupt[4] ^= 1; Files.write(manifest, corrupt);
            check(DirectoryImport.recoveries(retained, failCommit).isEmpty(), "damaged manifest is not a complete recovery");
            check(Arrays.equals(Files.readAllBytes(unconfirmed.document), before), "damaged metadata never deletes retained document");

            Path late = Files.createDirectory(work.resolve("late"));
            OriginRegistry lateRegistry = new OriginRegistry(work.resolve("late-private/origins.bin"), late, DirectoryImportCheck::identity);
            BooleanSupplier beforePublish = () -> {
                try (Stream<Path> folders = Files.list(late)) { return folders.noneMatch(p -> !p.getFileName().toString().startsWith(".")); }
                catch (IOException failure) { return false; }
            };
            fails(() -> run(new Tree(), late, lateRegistry, resources(ref("..", "images", "红 图.png")), beforePublish), "directory_import_cancelled");
            check(DirectoryImport.recoveries(late, lateRegistry).size() == 1, "late cancellation retains fully published bundle for explicit recovery");
            check(!Files.exists(work.resolve("late-private/origins.bin")), "late cancelled import has no invented origin receipt");
            check(Arrays.equals(tree.files.get("md"), BODY) && Arrays.equals(tree.files.get("png"), PNG), "source provider objects were never written");

            Path blocked = Files.createDirectory(work.resolve("blocked"));
            CountDownLatch entered = new CountDownLatch(1), release = new CountDownLatch(1), ended = new CountDownLatch(1);
            AtomicBoolean allowBlocked = new AtomicBoolean(true), rejected = new AtomicBoolean();
            Tree unresponsive = new Tree() {
                @Override public InputStream open(String id) {
                    return new ByteArrayInputStream(BODY) {
                        @Override public synchronized int read(byte[] bytes, int offset, int length) {
                            entered.countDown();
                            while (release.getCount() != 0) try { release.await(); } catch (InterruptedException ignored) { /* Simulate a noncooperating provider. */ }
                            return super.read(bytes, offset, length);
                        }
                    };
                }
            };
            ExecutorService appWorker = Executors.newSingleThreadExecutor();
            try (DirectoryImport.IO providerIO = new DirectoryImport.IO("directory-import-host-blocked")) {
                try {
                    check(providerIO.tryExecute(() -> {
                        try { run(unresponsive, blocked, rejectedOrigins, resources(), allowBlocked::get); }
                        catch (IOException cancelled) { rejected.set("directory_import_cancelled".equals(cancelled.getMessage())); }
                        finally { ended.countDown(); }
                    }), "isolated reader admits one provider task");
                    check(entered.await(2, TimeUnit.SECONDS), "provider is blocked inside read, without returning to cancellation polls");
                    allowBlocked.set(false);
                    check(!providerIO.tryExecute(() -> { throw new AssertionError("must not queue a second provider task"); }), "noncooperating provider cannot create queued reads or additional threads");
                    check(appWorker.submit(() -> "responsive").get(1, TimeUnit.SECONDS).equals("responsive"), "application worker stays responsive after folder cancellation");
                    check(ended.getCount() == 1, "cancel request is not falsely claimed to terminate an unresponsive provider");
                } finally { release.countDown(); appWorker.shutdownNow(); }
                check(ended.await(2, TimeUnit.SECONDS) && rejected.get(), "when provider returns, cancellation rejects publication");
                check(entries(blocked) == 0, "blocked and canceled read never publishes a partial import");
            }
        } finally {
            try (Stream<Path> paths = Files.walk(work)) { for (Path at : (Iterable<Path>)paths.sorted(Comparator.reverseOrder())::iterator) Files.delete(at); }
        }
        System.out.println("PASS: " + checks + " directory-import storage/scope checks (host tree adapter; no Android SAF/device claim)");
    }
}
