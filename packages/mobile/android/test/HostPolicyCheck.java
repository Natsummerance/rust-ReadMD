package org.readmd.mobile;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.util.Comparator;
import java.util.stream.Stream;

/** Runs on the host JDK; these are storage/origin checks, not an Android UI test. */
public final class HostPolicyCheck {
    private static int checks;
    private static void check(boolean value, String description) {
        if (!value) throw new AssertionError(description);
        checks++;
    }

    public static void main(String[] args) throws Exception {
        ReaderPolicy policy = new ReaderPolicy("http://127.0.0.1:43210/");
        check(policy.isReader("http://127.0.0.1:43210/#section"), "reader anchors");
        check(policy.sameOrigin("http://127.0.0.1:43210/api/save"), "kernel API origin");
        String[] outside = {"https://127.0.0.1:43210/", "http://127.0.0.1:43211/", "http://127.0.0.1/",
                "http://localhost:43210/", "http://127.0.0.1.evil:43210/", "http://evil@127.0.0.1:43210/",
                "http://127.0.0.1:43210@evil/", "file:///", "content://provider/file", "javascript:alert(1)", null};
        for (String url : outside) check(!policy.sameOrigin(url), "reject alternate origin: " + url);
        for (String url : new String[]{"http://127.0.0.1:43210/api/read", "http://127.0.0.1:43210/%2f",
                "http://127.0.0.1:43210/?redirect=evil", "http://127.0.0.1:43210/../"}) {
            check(!policy.isReader(url), "privileged main document path: " + url);
        }
        for (String url : new String[]{"http://127.0.0.1:0/", "http://127.0.0.1:65536/", "http://127.0.0.1:80/#x", "http://evil/"}) {
            boolean rejected = false;
            try { new ReaderPolicy(url); } catch (IllegalArgumentException expected) { rejected = true; }
            check(rejected, "reject malformed startup origin");
        }
        Path base = Paths.get(args[0]); Files.createDirectories(base);
        Path work = Files.createTempDirectory(base, "policy-");
        try {
            for (String name : new String[]{"../escape.md", "a/b.md", "a\\b.md", ".hidden.md", "evil.html", "a.md\u0000", null}) {
                boolean rejected = false;
                try { ImportStore.checkedName(name); } catch (IOException expected) { rejected = true; }
                check(rejected, "reject unsafe/unsupported import name");
            }
            check(ImportStore.checkedName("中文笔记.MD").equals("中文笔记.MD"), "preserve accepted Unicode names");
            Path first = ImportStore.copy(bytes("first"), "same.md", work);
            Path second = ImportStore.copy(bytes("second"), "same.md", work);
            check(!first.equals(second), "same-name imports have different identities");
            check(new String(Files.readAllBytes(first), StandardCharsets.UTF_8).equals("first"), "same-name import does not overwrite");
            check(new String(Files.readAllBytes(second), StandardCharsets.UTF_8).equals("second"), "second copy content");
            check(first.startsWith(work.toRealPath()), "copy stays inside private import root");
            long before = entries(work);
            boolean oversize = false;
            try {
                ImportStore.copy(new InputStream() {
                    @Override public int read() { return 0; }
                    @Override public int read(byte[] target, int offset, int length) { return length; }
                }, "large.md", work);
            } catch (IOException expected) { oversize = true; }
            check(oversize, "unbounded provider stream stops at 32 MiB");
            check(entries(work) == before, "oversize import leaves no partial file or directory");
            boolean failed = false;
            try {
                ImportStore.copy(new InputStream() {
                    private boolean first = true;
                    @Override public int read() throws IOException { throw new IOException("provider interrupted"); }
                    @Override public int read(byte[] value, int offset, int length) throws IOException {
                        if (!first) throw new IOException("provider interrupted");
                        first = false; value[offset] = 42; return 1;
                    }
                }, "interrupted.md", work);
            } catch (IOException expected) { failed = true; }
            check(failed, "provider interruption is reported");
            check(entries(work) == before, "interrupted import leaves no partial file or directory");
        } finally {
            try (Stream<Path> paths = Files.walk(work)) {
                for (Path path : (Iterable<Path>)paths.sorted(Comparator.reverseOrder())::iterator) Files.delete(path);
            }
        }
        System.out.println("PASS: " + checks + " origin and import-storage checks (host JDK; no device claim)");
    }

    private static InputStream bytes(String value) { return new ByteArrayInputStream(value.getBytes(StandardCharsets.UTF_8)); }
    private static long entries(Path directory) throws IOException {
        try (Stream<Path> paths = Files.walk(directory)) { return paths.count(); }
    }
}
