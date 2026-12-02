package org.readmd.mobile;

import android.app.Application;
import android.content.ContentResolver;
import android.content.res.AssetManager;
import android.database.Cursor;
import android.net.Uri;
import android.provider.OpenableColumns;
import org.json.JSONObject;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.ArrayList;
import java.util.List;
import java.util.function.BooleanSupplier;
import org.json.JSONArray;

/** The process owns one kernel. Activity recreation does not restart its server. */
public final class ReadMDApp extends Application {
    final ExecutorService worker = Executors.newSingleThreadExecutor();
    final DirectoryImport.IO directoryIO = new DirectoryImport.IO("ReadMD-folder-reader");
    final DirectoryImport.IO directoryCancel = new DirectoryImport.IO("ReadMD-folder-cancel");
    private Session session;
    private OriginRegistry originRegistry;

    private synchronized OriginRegistry origins() {
        // All app threads share the registry's existing synchronized boundary.
        if (originRegistry == null) originRegistry = new OriginRegistry(new File(getNoBackupFilesDir(), "document-origins-v1.bin").toPath(),
                new File(getFilesDir(), "readmd/documents/imports").toPath(), AndroidOriginIdentity::snapshot);
        return originRegistry;
    }

    boolean isRegisteredCopy(String path) { return origins().isRegisteredCopy(path); }

    private Path importsDirectory() { return new File(getFilesDir(), "readmd/documents/imports").toPath(); }

    static JSONObject checkedImportReply(String encoded) throws IOException {
        try {
            if (encoded == null || encoded.length() > 256 * 1024) throw DirectoryImport.failure("directory_import_analysis_failed");
            JSONObject value = new JSONObject(encoded);
            if (!value.optBoolean("ok")) {
                String code = value.optString("error_code", "directory_import_analysis_failed");
                throw DirectoryImport.failure(code.matches("directory_import_[a-z_]+") ? code : "directory_import_analysis_failed");
            }
            return value;
        } catch (org.json.JSONException failure) { throw DirectoryImport.failure("directory_import_analysis_failed"); }
    }
    DirectoryImport.Result importDirectoryDocument(AndroidDocumentTree tree, List<String> path, String documentId,
                                                   BooleanSupplier permitted) throws IOException {
        DirectoryImport.Resources resources = new DirectoryImport.Resources() {
            @Override public DirectoryImport.Analysis analyze(byte[] source) throws IOException {
                try {
                    JSONObject value = checkedImportReply(NativeKernel.importReferencesJson(source));
                    JSONArray items = value.getJSONArray("relative_images");
                    if (items.length() > DirectoryImport.MAX_IMAGES) throw DirectoryImport.failure("directory_import_budget");
                    List<DirectoryImport.Reference> refs = new ArrayList<>();
                    for (int at = 0; at < items.length(); at++) {
                        JSONArray parts = items.getJSONArray(at); List<String> components = new ArrayList<>();
                        if (parts.length() == 0 || parts.length() > DirectoryImport.MAX_DEPTH) throw DirectoryImport.failure("directory_import_scope");
                        for (int i = 0; i < parts.length(); i++) components.add(parts.getString(i));
                        refs.add(new DirectoryImport.Reference(components));
                    }
                    return new DirectoryImport.Analysis(refs, value.getInt("remote_images"));
                } catch (org.json.JSONException failure) { throw DirectoryImport.failure("directory_import_analysis_failed"); }
            }
            @Override public void validateImage(String name, byte[] source) throws IOException {
                checkedImportReply(NativeKernel.checkImportImageJson(name, source));
            }
        };
        return DirectoryImport.importDocument(tree, new ArrayList<>(path), documentId, importsDirectory(), origins(), resources, permitted);
    }
    DirectoryImport.RecoveryCursor retainedDirectoryImports() throws IOException { return new DirectoryImport.RecoveryCursor(importsDirectory()); }
    DirectoryImport.RecoveryPage retainedDirectoryImports(DirectoryImport.RecoveryCursor cursor, BooleanSupplier permitted) throws IOException {
        return cursor.next(origins(), permitted);
    }

    static final class Session {
        final String url;
        final String password;
        final ReaderPolicy policy;
        Session(JSONObject value) throws Exception {
            if (!value.optBoolean("ok")) throw new IOException(value.optString("error_code", "kernel_start_failed"));
            url = value.getString("url");
            password = value.getString("password");
            if (!password.matches("[a-f0-9]{32}")) throw new IOException("invalid_kernel_session");
            policy = new ReaderPolicy(url);
        }
    }

    synchronized Session start() throws Exception {
        if (session != null) return session;
        // Recover private snapshots left by process death, before any activity can export.
        ExportStore.cleanStale(new File(getCacheDir(), "document-exports").toPath());
        File data = new File(getFilesDir(), "readmd");
        if (!data.isDirectory() && !data.mkdirs()) throw new IOException("data_directory_unavailable");
        File assets = installAssets();
        String result = NativeKernel.start(data.getCanonicalPath(), assets.getCanonicalPath());
        if (result == null) throw new IOException("kernel_start_failed");
        session = new Session(new JSONObject(result));
        return session;
    }

    private File installAssets() throws Exception {
        long update = getPackageManager().getPackageInfo(getPackageName(), 0).lastUpdateTime;
        File target = new File(getNoBackupFilesDir(), "web-" + update);
        if (new File(target, ".ready").isFile() && new File(target, "index.html").isFile()) return target;
        File staging = new File(getNoBackupFilesDir(), "web-staging");
        deleteTree(staging);
        if (!staging.mkdirs()) throw new IOException("assets_directory_unavailable");
        try {
            copyAssets(getAssets(), "web", staging);
            if (!new File(staging, "index.html").isFile()) throw new IOException("assets_missing");
            Files.createFile(new File(staging, ".ready").toPath());
            deleteTree(target);
            Files.move(staging.toPath(), target.toPath(), StandardCopyOption.ATOMIC_MOVE);
            File[] old = getNoBackupFilesDir().listFiles();
            if (old != null) for (File entry : old) {
                if (entry.getName().startsWith("web-") && !entry.equals(target)) deleteTree(entry);
            }
            return target;
        } catch (Exception error) {
            deleteTree(staging);
            throw error;
        }
    }

    private static void copyAssets(AssetManager manager, String source, File target) throws IOException {
        String[] children = manager.list(source);
        if (children == null) throw new IOException("assets_missing");
        if (children.length == 0) {
            try (InputStream in = manager.open(source); OutputStream out = Files.newOutputStream(target.toPath())) {
                byte[] buffer = new byte[32 * 1024];
                for (int length; (length = in.read(buffer)) != -1;) out.write(buffer, 0, length);
            }
            return;
        }
        if (!target.isDirectory() && !target.mkdirs()) throw new IOException("assets_directory_unavailable");
        for (String name : children) copyAssets(manager, source + "/" + name, new File(target, name));
    }

    private static void deleteTree(File value) throws IOException {
        if (!value.exists()) return;
        // Do not follow symbolic links, even in the private installation directory.
        if (value.isDirectory() && !Files.isSymbolicLink(value.toPath())) {
            File[] children = value.listFiles();
            if (children == null) throw new IOException("assets_directory_unavailable");
            for (File child : children) deleteTree(child);
        }
        Files.delete(value.toPath());
    }

    String importDocument(Uri uri) throws IOException {
        if (uri == null || !"content".equals(uri.getScheme())) throw new IOException("只接受系统文件选择器提供的内容 URI");
        ContentResolver resolver = getContentResolver();
        String name = null;
        try (Cursor cursor = resolver.query(uri, new String[]{OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE}, null, null, null)) {
            if (cursor != null && cursor.moveToFirst()) {
                int nameIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
                if (nameIndex >= 0) name = cursor.getString(nameIndex);
                int sizeIndex = cursor.getColumnIndex(OpenableColumns.SIZE);
                if (sizeIndex >= 0 && !cursor.isNull(sizeIndex) && cursor.getLong(sizeIndex) > ImportStore.MAX_BYTES) {
                    throw new IOException("文件超过 32 MiB 导入上限");
                }
            }
        }
        ImportStore.checkedName(name);
        Path directory = new File(getFilesDir(), "readmd/documents/imports").toPath();
        try (InputStream source = resolver.openInputStream(uri)) {
            if (source == null) throw new IOException("无法读取所选文件");
            return ImportStore.copyRegistered(source, name, directory, origins()).toString();
        }
    }
}
