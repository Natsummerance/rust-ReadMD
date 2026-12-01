package org.readmd.mobile;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import java.util.Locale;
import java.util.UUID;

/** Creates bounded, app-owned copies. It deliberately has no original-write API. */
final class ImportStore {
    static final long MAX_BYTES = 32L * 1024 * 1024;
    private ImportStore() {}

    static Path copyRegistered(InputStream source, String name, Path directory, OriginRegistry origins) throws IOException {
        Path completed = copy(source, name, directory);
        // A registry failure must not erase completed user data or claim a successful registered import.
        try { origins.registerImportedCopy(completed); }
        catch (IOException | RuntimeException failure) {
            throw new IOException("无法持久确认副本来源；已完成的导入数据仍保留，请检查存储后重试", failure);
        }
        return completed;
    }

    static String checkedName(String name) throws IOException {
        if (name == null || name.isEmpty() || name.length() > 180
                || name.equals(".") || name.equals("..") || name.startsWith(".")
                || name.indexOf('/') >= 0 || name.indexOf('\\') >= 0
                || name.codePoints().anyMatch(value -> Character.isISOControl(value))) {
            throw new IOException("文件名无效");
        }
        String lower = name.toLowerCase(Locale.ROOT);
        if (!lower.matches(".+\\.(md|markdown|mdown|mkd|mdx|txt)")) {
            throw new IOException("目前只支持导入 Markdown 和 TXT 文件");
        }
        return name;
    }

    static Path copy(InputStream source, String name, Path directory) throws IOException {
        name = checkedName(name);
        Files.createDirectories(directory);
        Path folder = directory.resolve(UUID.randomUUID().toString());
        Files.createDirectory(folder);
        Path partial = folder.resolve(".partial");
        Path target = folder.resolve(name);
        boolean complete = false;
        try {
            try (OutputStream out = Files.newOutputStream(partial, StandardOpenOption.CREATE_NEW)) {
                byte[] buffer = new byte[16 * 1024];
                long total = 0;
                for (int length; (length = source.read(buffer)) != -1;) {
                    total += length;
                    if (total > MAX_BYTES) throw new IOException("文件超过 32 MiB 导入上限");
                    out.write(buffer, 0, length);
                }
            }
            Files.move(partial, target, StandardCopyOption.ATOMIC_MOVE);
            complete = true;
            return target.toRealPath();
        } finally {
            if (!complete) {
                Files.deleteIfExists(partial);
                Files.deleteIfExists(target);
                Files.deleteIfExists(folder);
            }
        }
    }
}
