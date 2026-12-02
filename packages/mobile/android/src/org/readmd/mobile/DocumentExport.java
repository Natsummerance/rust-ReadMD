package org.readmd.mobile;

import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.webkit.WebMessage;
import android.webkit.WebMessagePort;
import android.webkit.WebView;
import org.json.JSONException;
import org.json.JSONObject;
import org.json.JSONArray;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.UUID;
import java.util.concurrent.Executor;
import java.util.function.BooleanSupplier;

/** A main-document-only message port, not an addJavascriptInterface object. */
final class DocumentExport {
    static final int CREATE_DOCUMENT = 12;
    private static final long UPLOAD_TIMEOUT = 60_000;
    private static final long PICKER_TIMEOUT = 30 * 60_000;
    private final Activity activity;
    private final WebView web;
    private final String origin;
    private final Executor worker;
    private final Path directory;
    private final BooleanSupplier trusted;
    private final BooleanSupplier canBegin;
    private final Runnable idle;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final String script;
    private WebMessagePort port;
    private String nonce;
    private Transfer current;
    // A late result from a cancelled/expired picker must never export a newer snapshot.
    private Transfer pickerTask;

    private static final class Transfer {
        final String id = UUID.randomUUID().toString();
        volatile boolean cancelled;
        // Only the application worker touches the snapshot and its file descriptor.
        ExportStore snapshot;
        boolean ioBusy;
        String saveRequest;
        Runnable timeout;
    }

    DocumentExport(Activity activity, WebView web, String origin, Executor worker, Path directory,
                   BooleanSupplier trusted, BooleanSupplier canBegin, Runnable idle) throws IOException {
        this.activity = activity; this.web = web; this.origin = origin; this.worker = worker;
        this.directory = directory; this.trusted = trusted; this.canBegin = canBegin; this.idle = idle;
        try (InputStream input = activity.getAssets().open("readmd-export-bridge.js")) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            byte[] buffer = new byte[4096];
            for (int length; (length = input.read(buffer)) != -1;) {
                if (bytes.size() + length > 32 * 1024) throw new IOException("另存桥资源无效");
                bytes.write(buffer, 0, length);
            }
            script = new String(bytes.toByteArray(), StandardCharsets.UTF_8);
        }
    }

    boolean isBusy() { return current != null || pickerTask != null; }

    void install(String capability) {
        reset();
        nonce = capability;
        final String installed = nonce;
        WebMessagePort[] channels = web.createWebMessageChannel();
        port = channels[0];
        port.setWebMessageCallback(new WebMessagePort.WebMessageCallback() {
            @Override public void onMessage(WebMessagePort source, WebMessage message) {
                if (source != port || !installed.equals(nonce) || !trusted.getAsBoolean()) return;
                receive(message);
            }
        });
        web.evaluateJavascript(script + "(" + JSONObject.quote(installed) + ");", ignored -> {
            if (!installed.equals(nonce) || !trusted.getAsBoolean()) { channels[1].close(); return; }
            // Exact target origin and main frame only. No content or credentials enter a URL.
            web.postWebMessage(new WebMessage("readmd-export:" + installed,
                    new WebMessagePort[]{channels[1]}), Uri.parse(origin));
        });
    }

    void reset() {
        nonce = null;
        if (port != null) { port.close(); port = null; }
        abandon(current);
    }

    private void receive(WebMessage message) {
        WebMessagePort[] unexpected = message.getPorts();
        if (unexpected != null && unexpected.length != 0) {
            for (WebMessagePort value : unexpected) value.close();
            abandon(current); return;
        }
        String text = message.getData();
        if (text == null || text.length() > ExportStore.MAX_ENCODED_CHUNK + 1024) { abandon(current); return; }
        String request = null;
        try {
            JSONObject value = new JSONObject(text);
            request = value.optString("request", "");
            if (!request.matches("[1-9][0-9]{0,9}") || !nonce.equals(value.opt("nonce"))) return;
            String action = value.optString("action", "");
            if ("origin".equals(action)) {
                keys(value, "nonce", "request", "action", "path");
                String path = value.getString("path");
                if (path.length() > 32768 || path.indexOf(0) >= 0) throw new IOException("invalid_origin_request");
                final String reply = request, page = nonce;
                worker.execute(() -> {
                    boolean confirmed = ((ReadMDApp)activity.getApplication()).isRegisteredCopy(path);
                    main.post(() -> { if (page.equals(nonce) && trusted.getAsBoolean()) answer(reply, object("copy", confirmed), null); });
                });
                return;
            }
            if ("begin".equals(action)) {
                keys(value, "nonce", "request", "action", "name", "size");
                if (isBusy() || !canBegin.getAsBoolean()) { answer(request, null, "已有文件选择或保存任务"); return; }
                String name = ExportStore.checkedName(value.getString("name"));
                long size = integer(value, "size", ExportStore.MAX_BYTES);
                Transfer task = new Transfer(); current = task; task.ioBusy = true;
                arm(task, UPLOAD_TIMEOUT);
                final String reply = request;
                worker.execute(() -> {
                    try {
                        if (!task.cancelled) task.snapshot = new ExportStore(directory, name, size);
                        main.post(() -> {
                            if (!active(task)) return;
                            task.ioBusy = false;
                            answer(reply, object("transfer", task.id), null);
                        });
                    } catch (Exception error) { main.post(() -> fail(task, reply, "无法准备另存文件；草稿仍保留")); }
                });
                return;
            }
            String transfer = value.optString("transfer", "");
            Transfer task = current;
            if (task == null || !task.id.equals(transfer)) { answer(request, null, "另存任务已结束"); return; }
            if ("cancel".equals(action)) {
                keys(value, "nonce", "request", "action", "transfer");
                if (task.saveRequest != null) answer(task.saveRequest, object("canceled", true), null);
                abandon(task); answer(request, object("canceled", true), null); return;
            }
            if (task.ioBusy || task.saveRequest != null) { answer(request, null, "另存任务正在处理"); return; }
            if ("chunk".equals(action)) {
                keys(value, "nonce", "request", "action", "transfer", "index", "data");
                int index = (int)integer(value, "index", (ExportStore.MAX_BYTES + ExportStore.CHUNK_BYTES - 1) / ExportStore.CHUNK_BYTES);
                String data = value.getString("data");
                task.ioBusy = true; arm(task, UPLOAD_TIMEOUT);
                final String reply = request;
                worker.execute(() -> {
                    try {
                        if (!task.cancelled) task.snapshot.append(index, data);
                        main.post(() -> {
                            if (!active(task)) return;
                            task.ioBusy = false; answer(reply, object("accepted", true), null);
                        });
                    } catch (Exception error) { main.post(() -> fail(task, reply, "另存数据传输失败；草稿仍保留")); }
                });
            } else if ("save".equals(action)) {
                keys(value, "nonce", "request", "action", "transfer", "chunks");
                int chunks = (int)integer(value, "chunks", (ExportStore.MAX_BYTES + ExportStore.CHUNK_BYTES - 1) / ExportStore.CHUNK_BYTES);
                task.saveRequest = request; task.ioBusy = true; arm(task, UPLOAD_TIMEOUT);
                worker.execute(() -> {
                    try {
                        if (!task.cancelled) {
                            task.snapshot.seal(chunks);
                            task.snapshot.requireStandalone(source -> {
                                try {
                                    JSONObject checked = ReadMDApp.checkedImportReply(NativeKernel.importReferencesJson(source));
                                    JSONArray images = checked.getJSONArray("relative_images");
                                    if (images.length() != 0) throw new IOException("export_relative_images_not_supported");
                                } catch (JSONException invalid) { throw new IOException("directory_import_analysis_failed"); }
                            }, () -> !task.cancelled);
                        }
                        main.post(() -> showPicker(task));
                    } catch (Exception | LinkageError error) {
                        String failureMessage = "export_relative_images_not_supported".equals(error.getMessage())
                                ? words("普通 Markdown/TXT 副本无法携带相对图片，请改导出 HTML 或 PDF。原件和草稿仍保留。", "A plain Markdown/TXT copy cannot include relative image files. Export HTML or PDF instead. Originals and drafts are retained.")
                                : words("无法核验另存内容；原件和草稿仍保留。", "The export contents could not be verified. Originals and drafts are retained.");
                        main.post(() -> fail(task, task.saveRequest, failureMessage));
                    }
                });
            } else throw new IOException("invalid_export_action");
        } catch (Exception error) {
            if (request != null && request.matches("[1-9][0-9]{0,9}")) answer(request, null, "另存请求无效；草稿仍保留");
            abandon(current);
        }
    }

    private void showPicker(Transfer task) {
        if (!active(task)) return;
        arm(task, PICKER_TIMEOUT);
        Intent picker = new Intent(Intent.ACTION_CREATE_DOCUMENT);
        picker.addCategory(Intent.CATEGORY_OPENABLE);
        try { picker.setType(ExportStore.mimeType(task.snapshot.name)); }
        catch (IOException invalid) { fail(task, task.saveRequest, "另存文件名无效；草稿仍保留"); return; }
        picker.putExtra(Intent.EXTRA_TITLE, task.snapshot.name);
        picker.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        pickerTask = task;
        try { activity.startActivityForResult(picker, CREATE_DOCUMENT); }
        catch (ActivityNotFoundException | SecurityException error) {
            pickerTask = null; fail(task, task.saveRequest, "系统保存选择器不可用；草稿仍保留");
        }
    }

    void result(int resultCode, Intent data) {
        Transfer task = pickerTask; pickerTask = null;
        if (task == null || task.saveRequest == null) return;
        if (!active(task)) { abandon(task); idle.run(); return; }
        Uri uri = resultCode == Activity.RESULT_OK && data != null ? data.getData() : null;
        if (uri == null) {
            answer(task.saveRequest, object("canceled", true), null); abandon(task); return;
        }
        if (!"content".equals(uri.getScheme())) { fail(task, task.saveRequest, "只接受系统文件选择器提供的内容 URI"); return; }
        arm(task, UPLOAD_TIMEOUT);
        worker.execute(() -> {
            try {
                if (task.cancelled) return;
                // Closing output may finalize a cloud-provider upload. Verify only after close.
                try (OutputStream out = activity.getContentResolver().openOutputStream(uri, "wt")) {
                    if (out == null) throw new IOException("provider_unavailable");
                    task.snapshot.copyTo(out, () -> !task.cancelled);
                }
                try (InputStream input = activity.getContentResolver().openInputStream(uri)) {
                    task.snapshot.verify(input, () -> !task.cancelled);
                }
                main.post(() -> {
                    if (!active(task)) return;
                    answer(task.saveRequest, object("saved", true, "exportedCopy", true), null);
                    abandon(task);
                });
            } catch (Exception error) {
                // Never delete a user-selected provider URI, even if its write or readback failed.
                main.post(() -> fail(task, task.saveRequest, "未能确认另存文件，请检查所选位置；草稿仍保留"));
            }
        });
    }

    private boolean active(Transfer task) { return task == current && !task.cancelled && trusted.getAsBoolean(); }

    private void arm(Transfer task, long delay) {
        if (task.timeout != null) main.removeCallbacks(task.timeout);
        task.timeout = () -> fail(task, task.saveRequest, "另存任务已超时；草稿仍保留");
        main.postDelayed(task.timeout, delay);
    }

    private void fail(Transfer task, String request, String message) {
        if (task != current || task.cancelled) return;
        if (request != null) answer(request, null, message);
        abandon(task);
    }

    private void abandon(Transfer task) {
        if (task == null) return;
        task.cancelled = true;
        if (task.timeout != null) main.removeCallbacks(task.timeout);
        if (current == task) current = null;
        worker.execute(() -> { try { if (task.snapshot != null) task.snapshot.close(); } catch (IOException ignored) {} });
        idle.run();
    }

    private void answer(String request, JSONObject result, String error) {
        if (port == null || nonce == null || !trusted.getAsBoolean()) return;
        JSONObject response = object("nonce", nonce, "request", request, "result", result, "error", error);
        try { port.postMessage(new WebMessage(response.toString())); }
        catch (IllegalStateException ignored) { reset(); }
    }

    private static JSONObject object(Object... pairs) {
        JSONObject value = new JSONObject();
        try { for (int at = 0; at < pairs.length; at += 2) value.put((String)pairs[at], pairs[at + 1]); }
        catch (JSONException impossible) { throw new IllegalStateException(impossible); }
        return value;
    }

    private static String words(String chinese, String english) {
        return "zh".equals(java.util.Locale.getDefault().getLanguage()) ? chinese : english;
    }

    private static long integer(JSONObject value, String key, long max) throws Exception {
        Object number = value.get(key);
        if (!(number instanceof Integer) && !(number instanceof Long)) throw new IOException("invalid_export_integer");
        long result = ((Number)number).longValue();
        if (result < 0 || result > max) throw new IOException("invalid_export_integer");
        return result;
    }

    private static void keys(JSONObject value, String... required) throws IOException {
        if (value.length() != required.length) throw new IOException("invalid_export_fields");
        for (String key : required) if (!value.has(key)) throw new IOException("invalid_export_fields");
    }
}
