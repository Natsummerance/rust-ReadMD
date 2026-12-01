package org.readmd.mobile;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.nio.file.attribute.BasicFileAttributes;
import java.security.MessageDigest;
import java.util.*;
import java.util.stream.Stream;

/** Real private files and registry bytes, with injected native identity/commit failures. */
public final class OriginRegistryCheck {
    private static int checks;
    private static void check(boolean value, String description) {
        if (!value) throw new AssertionError(description); checks++;
    }
    // Host substitute for Android's fd stat+ctime+mtime+digest snapshot.
    private static String identity(Path path) throws IOException {
        BasicFileAttributes attrs = Files.readAttributes(path, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
        if (attrs.fileKey() == null || !attrs.isRegularFile()
                || ((Number)Files.getAttribute(path, "unix:nlink", LinkOption.NOFOLLOW_LINKS)).longValue() != 1) throw new IOException("unconfirmed");
        try { return attrs.fileKey() + ":" + attrs.creationTime() + ":" + attrs.lastModifiedTime() + ":" + attrs.size()
                + ":" + Base64.getEncoder().encodeToString(MessageDigest.getInstance("SHA-256").digest(Files.readAllBytes(path))); }
        catch (java.security.NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }
    private static InputStream bytes(String value) { return new ByteArrayInputStream(value.getBytes(StandardCharsets.UTF_8)); }
    private static void fails(IO action, String message) throws Exception {
        try { action.run(); throw new AssertionError(message); } catch (IOException expected) { checks++; }
    }
    interface IO { void run() throws Exception; }
    public static void main(String[] args) throws Exception {
        Path work = Files.createTempDirectory(Paths.get(args[0]), "origins-");
        try {
            Path root = Files.createDirectories(work.resolve("imports")), file = work.resolve("private/origins.bin");
            OriginRegistry registry = new OriginRegistry(file, root, OriginRegistryCheck::identity);
            Path first = ImportStore.copyRegistered(bytes("synthetic first"), "same.md", root, registry);
            Path second = ImportStore.copyRegistered(bytes("synthetic second"), "same.md", root, registry);
            check(registry.isRegisteredCopy(first.toString()) && registry.isRegisteredCopy(second.toString()), "independent same-name successful imports registered");
            OriginRegistry restarted = new OriginRegistry(file, root, OriginRegistryCheck::identity);
            check(restarted.isRegisteredCopy(first.toString()), "new process object restores from private disk without session/recent/index/port state");
            Path unregistered = ImportStore.copy(bytes("legacy copy"), "legacy.md", root);
            check(!restarted.isRegisteredCopy(unregistered.toString()), "private path prefix alone proves nothing for legacy files");
            Path outside = Files.writeString(work.resolve("original.md"), "original");
            check(!restarted.isRegisteredCopy(outside.toString()), "outside original is never registered by query");
            check(!restarted.isRegisteredCopy(first.getParent().resolve("../" + first.getParent().getFileName() + "/same.md").toString()), "noncanonical alias is unconfirmed");
            Path link = root.resolve("alias.md"); Files.createSymbolicLink(link, first);
            check(!restarted.isRegisteredCopy(link.toString()), "symlink alias unconfirmed");
            Path hardlink = root.resolve("hardlink.md"); Files.createLink(hardlink, first);
            check(!restarted.isRegisteredCopy(first.toString()), "changed link count unconfirmed"); Files.delete(hardlink);
            Path replacement = Files.writeString(first.getParent().resolve("replacement.md"), "synthetic first");
            String previous = identity(first);
            Files.move(replacement, first, StandardCopyOption.ATOMIC_MOVE, StandardCopyOption.REPLACE_EXISTING);
            check(!identity(first).equals(previous) && !restarted.isRegisteredCopy(first.toString()), "same path and bytes with replaced object unconfirmed");
            Files.writeString(second, "edited by ordinary save");
            check(!restarted.isRegisteredCopy(second.toString()), "changed content unconfirmed without mutation hook");
            check(!new OriginRegistry(file, root, at -> { throw new IOException("stat failed"); }).isRegisteredCopy(second.toString()), "identity lookup failure is unconfirmed");
            byte[] good = Files.readAllBytes(file);
            for (byte[] damaged : new byte[][] { new byte[0], Arrays.copyOf(good, 17), good.clone() }) {
                if (damaged.length == good.length) damaged[9] ^= 1;
                Files.write(file, damaged);
                check(!new OriginRegistry(file, root, OriginRegistryCheck::identity).isRegisteredCopy(first.toString()), "corrupt registry unconfirmed");
                fails(() -> ImportStore.copyRegistered(bytes("retained on damaged history"), "retained.md", root, registry), "damaged registry refuses new success");
                check(Arrays.equals(Files.readAllBytes(file), damaged), "damaged history is preserved, never reset");
                check(Files.readString(first).equals("synthetic first"), "corruption never erases existing copy");
            }
            try (Stream<Path> paths = Files.walk(root)) {
                List<Path> completed = paths.filter(at -> at.getFileName().toString().equals("retained.md")).toList();
                check(completed.size() == 3, "each refused corrupt-history import retains its own completed copy");
                for (Path at : completed) check(Files.readString(at).equals("retained on damaged history"), "retained import bytes intact");
            }
            Files.write(file, good);
            Set<Path> before;
            try (Stream<Path> paths = Files.walk(root)) { before = new HashSet<>(paths.toList()); }
            OriginRegistry noWrite = new OriginRegistry(file, root, OriginRegistryCheck::identity, (at, data) -> { throw new IOException("disk full"); });
            fails(() -> ImportStore.copyRegistered(bytes("complete despite failed metadata write"), "write-failed.md", root, noWrite), "failed persistence cannot return an import path");
            check(Arrays.equals(good, Files.readAllBytes(file)), "failed metadata write keeps previous registry bytes");
            try (Stream<Path> paths = Files.walk(root)) {
                List<Path> completed = paths.filter(at -> !before.contains(at) && Files.isRegularFile(at)).toList();
                check(completed.size() == 1 && Files.readString(completed.get(0)).equals("complete despite failed metadata write"), "completed copy remains intact after registry write failure");
                check(!noWrite.isRegisteredCopy(completed.get(0).toString()), "uncommitted copy remains unconfirmed");
            }
            OriginRegistry noReadback = new OriginRegistry(file, root, OriginRegistryCheck::identity, (at, data) -> {});
            fails(() -> ImportStore.copyRegistered(bytes("readback retained"), "readback.md", root, noReadback), "success requires committed readback match");
            check(Arrays.equals(good, Files.readAllBytes(file)), "unacknowledged registration does not rewrite historical data");
            Path missing = file.resolveSibling("missing.bin");
            check(!new OriginRegistry(missing, root, OriginRegistryCheck::identity).isRegisteredCopy(first.toString()), "missing history is unconfirmed");
            check(!Files.exists(missing), "query never writes or repairs registry");
            final int[] writes = { 0 };
            OriginRegistry shouldNotRegister = new OriginRegistry(file, root, OriginRegistryCheck::identity, (at, data) -> { writes[0]++; });
            fails(() -> ImportStore.copyRegistered(new InputStream() { public int read() throws IOException { throw new IOException("interrupted provider"); } }, "incomplete.md", root, shouldNotRegister), "interrupted import fails before registration");
            check(writes[0] == 0 && Arrays.equals(good, Files.readAllBytes(file)), "incomplete import never touches registry history");
            check(Files.readString(outside).equals("original"), "registry tests and failures never write the system original");
        } finally {
            try (Stream<Path> paths = Files.walk(work)) {
                for (Path at : (Iterable<Path>)paths.sorted(Comparator.reverseOrder())::iterator) Files.delete(at);
            }
        }
        System.out.println("PASS: " + checks + " native origin registry checks (host JDK; no Android device claim)");
    }
}
