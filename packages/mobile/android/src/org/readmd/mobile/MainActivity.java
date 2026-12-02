package org.readmd.mobile;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.Gravity;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.webkit.CookieManager;
import android.webkit.HttpAuthHandler;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.TextView;
import android.widget.Toast;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.IOException;
import java.security.SecureRandom;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.concurrent.atomic.AtomicBoolean;

/** One shared frontend, with its existing sidebar; no native bottom navigation. */
public final class MainActivity extends Activity {
    private static final int PICK_DOCUMENT = 10;
    private static final int PICK_WEB_FILE = 11;
    private static final int PICK_DOCUMENT_TREE = 13;
    private final ArrayDeque<Uri> incoming = new ArrayDeque<>();
    private WebView web;
    private ReadMDApp.Session session;
    private String bridgeToken;
    private String pendingPick;
    private String pendingToken;
    private String mainDocumentUrl;
    private ValueCallback<Uri[]> webFileCallback;
    private boolean pageReady;
    private boolean incomingBusy;
    private DocumentExport documentExport;
    private final DocumentPickerState documentPickers = new DocumentPickerState();
    private AlertDialog pickDialog;
    private DirectorySelection directorySelection;
    private final Handler directoryMain = new Handler(Looper.getMainLooper());

    private static final class DirectorySelection {
        final AtomicBoolean permitted = new AtomicBoolean(true);
        final ArrayList<String> ids = new ArrayList<>(), path = new ArrayList<>();
        AndroidDocumentTree tree;
        AlertDialog dialog;
        Runnable deadline;
        volatile boolean providerBusy;
        volatile DirectoryImport.RecoveryCursor recoveries;
    }

    private static String words(String chinese, String english) {
        return "zh".equals(Locale.getDefault().getLanguage()) ? chinese : english;
    }

    private ReadMDApp app() { return (ReadMDApp)getApplication(); }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        FrameLayout root = new FrameLayout(this);
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            if (Build.VERSION.SDK_INT >= 30) {
                android.graphics.Insets safe = insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                view.setPadding(safe.left, safe.top, safe.right, safe.bottom);
            } else {
                view.setPadding(insets.getSystemWindowInsetLeft(), insets.getSystemWindowInsetTop(),
                        insets.getSystemWindowInsetRight(), insets.getSystemWindowInsetBottom());
            }
            return insets;
        });
        setContentView(root);
        TextView status = new TextView(this);
        status.setText("正在启动 ReadMD…");
        status.setGravity(Gravity.CENTER);
        root.addView(status, new FrameLayout.LayoutParams(-1, -1));
        receive(getIntent());
        app().worker.execute(() -> {
            try {
                ReadMDApp.Session running = app().start();
                runOnUiThread(() -> {
                    if (isDestroyed()) return;
                    session = running;
                    root.removeAllViews();
                    configureWeb(root);
                });
            } catch (Exception | LinkageError error) {
                runOnUiThread(() -> {
                    if (!isDestroyed()) status.setText("ReadMD 启动失败，请检查应用构建。\n" + safeMessage(error));
                });
            }
        });
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void configureWeb(FrameLayout root) {
        web = new WebView(this);
        WebView.setWebContentsDebuggingEnabled(false);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setAllowFileAccessFromFileURLs(false);
        settings.setAllowUniversalAccessFromFileURLs(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setJavaScriptCanOpenWindowsAutomatically(false);
        settings.setSupportMultipleWindows(false);
        settings.setSafeBrowsingEnabled(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false);
        web.setWebViewClient(new ReaderClient());
        web.setWebChromeClient(new WebChromeClient() {
            @Override public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> reply, FileChooserParams params) {
                if (!trustedPage() || pendingPick != null || incomingBusy || webFileCallback != null || exporting()) {
                    reply.onReceiveValue(null); return true;
                }
                webFileCallback = reply;
                try { startActivityForResult(params.createIntent(), PICK_WEB_FILE); }
                catch (ActivityNotFoundException error) { finishWebFile(null); }
                return true;
            }
        });
        root.addView(web, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        try {
            documentExport = new DocumentExport(this, web, session.url, app().worker,
                    new File(getCacheDir(), "document-exports").toPath(), this::trustedPage,
                    () -> pendingPick == null && !incomingBusy && webFileCallback == null, this::deliverIncoming);
        } catch (IOException error) { Toast.makeText(this, "系统另存功能不可用，请检查应用构建", Toast.LENGTH_LONG).show(); }
        mainDocumentUrl = session.url;
        web.loadUrl(session.url);
    }

    private boolean trustedPage() {
        return pageReady && session != null && web != null && session.policy.isReader(web.getUrl());
    }

    private boolean exporting() { return documentExport != null && documentExport.isBusy(); }

    private final class ReaderClient extends WebViewClient {
        @Override public void onPageStarted(WebView view, String url, Bitmap icon) {
            pageReady = false;
            invalidateDocumentPick();
            bridgeToken = null;
            if (documentExport != null) documentExport.reset();
            mainDocumentUrl = session.policy.isReader(url) ? url : null;
            if (mainDocumentUrl == null) view.stopLoading();
            super.onPageStarted(view, url, icon);
        }

        @Override public void onPageFinished(WebView view, String url) {
            if (!session.policy.isReader(url) || !session.policy.isReader(view.getUrl())) return;
            byte[] token = new byte[24]; new SecureRandom().nextBytes(token);
            StringBuilder hex = new StringBuilder();
            for (byte value : token) hex.append(String.format(java.util.Locale.ROOT, "%02x", value & 255));
            bridgeToken = hex.toString();
            final String pageToken = bridgeToken;
            // A capability in the main document avoids exposing a Java object to every iframe.
            String script = "(()=>{window.READMD_ANDROID=true;window.dispatchEvent(new Event('readmd:android-origin-ready'));const pending=new Map();let seq=0;const token=" + JSONObject.quote(bridgeToken) + ";"
                    + "window.__readmdAndroidReply=(id,result,error)=>{const p=pending.get(id);if(!p)return;pending.delete(id);error?p.reject(new Error(error)):p.resolve(result);};"
                    + "window.ReadMDNativePickDocument=()=>new Promise((resolve,reject)=>{const id=String(++seq);pending.set(id,{resolve,reject});"
                    + "location.href='readmd-native://document/pick?nonce='+token+'&request='+id;});})();";
            view.evaluateJavascript(script, ignored -> {
                if (isDestroyed() || !pageToken.equals(bridgeToken) || !session.policy.isReader(web.getUrl())) return;
                pageReady = true;
                if (documentExport != null) documentExport.install(pageToken);
                deliverIncoming();
            });
        }

        @Override public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri url = request.getUrl();
            if ("readmd-native".equals(url.getScheme())) {
                if (request.isForMainFrame() && trustedPage()) handlePick(url);
                return true;
            }
            if (request.isForMainFrame()) return !session.policy.isReader(url.toString());
            return !session.policy.sameOrigin(url.toString()) && !"about:blank".equals(url.toString());
        }

        @Override public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            String url = request.getUrl().toString();
            if (session.policy.sameOrigin(url) && (!request.isForMainFrame() || session.policy.isReader(url))) return null;
            return new WebResourceResponse("text/plain", "UTF-8", 403, "Blocked", Collections.emptyMap(), new ByteArrayInputStream(new byte[0]));
        }

        @Override public void onReceivedHttpAuthRequest(WebView view, HttpAuthHandler handler, String host, String realm) {
            // Other ports/origins are blocked before loading. Never fill system or remote challenges.
            if ("127.0.0.1".equals(host) && "ReadMD Mobile".equals(realm) && session.policy.isReader(mainDocumentUrl)) {
                handler.proceed("readmd", session.password);
            } else handler.cancel();
        }
    }

    private void handlePick(Uri uri) {
        Set<String> keys = uri.getQueryParameterNames();
        String id = uri.getQueryParameter("request");
        if (!"document".equals(uri.getEncodedAuthority()) || !"/pick".equals(uri.getEncodedPath())
                || uri.getFragment() != null || keys.size() != 2 || !keys.contains("nonce") || !keys.contains("request")
                || uri.getQueryParameters("nonce").size() != 1 || uri.getQueryParameters("request").size() != 1
                || !bridgeToken.equals(uri.getQueryParameter("nonce")) || id == null || !id.matches("[1-9][0-9]{0,9}")) return;
        if (pendingPick != null || incomingBusy || webFileCallback != null || exporting()) { reply(id, null, "已有文件选择任务"); return; }
        pendingPick = id;
        pendingToken = bridgeToken;
        pickDialog = new AlertDialog.Builder(this).setTitle(words("导入副本", "Import a copy"))
                .setMessage(words("文件会复制到 ReadMD。编辑和保存只修改应用内副本，不会写回原文件；卸载应用会删除副本。", "Files are copied into ReadMD. Editing and saving affect only the app copy. Originals stay unchanged; uninstalling removes app copies."))
                .setPositiveButton(words("单个文件", "One file"), (dialog, which) -> {
            Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            picker.addCategory(Intent.CATEGORY_OPENABLE);
            picker.setType("*/*");
            picker.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            launchDocumentPicker(picker, PICK_DOCUMENT);
                })
                .setNeutralButton(words("目录与图片", "Folder and images"), (dialog, which) -> chooseDirectoryMode())
                .setNegativeButton(words("取消", "Cancel"), (dialog, which) -> finishPick(null, null))
                .setOnCancelListener(dialog -> finishPick(null, null)).show();
    }

    private void launchDocumentPicker(Intent intent, int kind) {
        if (!trustedPage() || pendingPick == null || !bridgeToken.equals(pendingToken)) return;
        DocumentPickerState.Ticket ticket = null;
        try {
            ticket = documentPickers.launch(kind, pendingPick, pendingToken);
            startActivityForResult(intent, ticket.code);
        } catch (ActivityNotFoundException | SecurityException | IOException unavailable) {
            if (ticket != null) documentPickers.take(ticket.code);
            finishPick(null, words("系统文件选择器不可用；原件和草稿仍保留", "The system file picker is unavailable. Originals and drafts are retained."));
        }
    }

    private void invalidateDocumentPick() {
        documentPickers.nextPage(); pendingPick = null; pendingToken = null;
        if (pickDialog != null) { pickDialog.dismiss(); pickDialog = null; }
        DirectorySelection selection = directorySelection; directorySelection = null;
        if (selection != null) releaseDirectory(selection);
    }

    private void chooseDirectoryMode() {
        if (!trustedPage() || pendingPick == null) { finishPick(null, null); return; }
        pickDialog = new AlertDialog.Builder(this).setTitle(words("目录与图片", "Folder and images"))
                .setMessage(words("请在系统选择器授权文档与图片所在的共同目录，再选择 Markdown 或 TXT。只复制所选文档及引用图片，不修改原件。", "Choose the shared parent folder in the system picker, then select a Markdown or TXT document. Only that document and its referenced images are copied. Originals stay unchanged."))
                .setPositiveButton(words("选择目录", "Choose folder"), (dialog, which) -> {
                    Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE);
                    picker.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    launchDocumentPicker(picker, PICK_DOCUMENT_TREE);
                })
                .setNeutralButton(words("保留副本", "Retained copies"), (dialog, which) -> showRetainedImports())
                .setNegativeButton(words("取消", "Cancel"), (dialog, which) -> finishPick(null, null))
                .setOnCancelListener(dialog -> finishPick(null, null)).show();
    }

    private boolean directoryActive(DirectorySelection selection) {
        return directorySelection == selection && selection.permitted.get() && !isDestroyed()
                && pendingPick != null && trustedPage() && bridgeToken.equals(pendingToken);
    }

    private void directoryBusy(DirectorySelection selection) {
        if (selection.dialog != null) selection.dialog.dismiss();
        directoryIdle(selection);
        selection.deadline = () -> directoryFailed(selection, DirectoryImport.failure("directory_import_provider_unresponsive"));
        directoryMain.postDelayed(selection.deadline, 60_000);
        selection.dialog = new AlertDialog.Builder(this).setTitle(words("导入副本", "Import a copy"))
                .setMessage(words("正在读取并核验…", "Reading and verifying…"))
                .setNegativeButton(words("取消", "Cancel"), (dialog, which) -> cancelDirectory())
                .setOnCancelListener(dialog -> cancelDirectory()).create();
        selection.dialog.show();
    }

    private void directoryIdle(DirectorySelection selection) {
        if (selection.deadline != null) directoryMain.removeCallbacks(selection.deadline);
        selection.deadline = null;
    }

    private void releaseDirectory(DirectorySelection selection) {
        selection.permitted.set(false); directoryIdle(selection);
        if (selection.tree != null) app().directoryCancel.tryExecute(selection.tree::cancel);
        app().worker.execute(() -> { if (selection.recoveries != null) try { selection.recoveries.close(); } catch (IOException ignored) {} });
        if (selection.dialog != null) selection.dialog.dismiss();
    }

    private void directoryExecute(DirectorySelection selection, Runnable action) {
        if (!directoryActive(selection)) return;
        selection.providerBusy = true;
        if (!app().directoryIO.tryExecute(() -> {
            try { action.run(); } finally { selection.providerBusy = false; }
        })) {
            selection.providerBusy = false;
            directoryFailed(selection, DirectoryImport.failure("directory_import_reader_busy"));
        }
    }

    private void cancelDirectory() {
        DirectorySelection selection = directorySelection; directorySelection = null;
        if (selection != null) {
            boolean pending = selection.providerBusy; releaseDirectory(selection);
            if (pending && !isDestroyed()) Toast.makeText(this,
                    words("已请求取消；提供方可能仍在读取。若无法再次导入，请重启应用。", "Cancellation requested; the provider may still be reading. Restart the app if another folder import cannot start."), Toast.LENGTH_LONG).show();
        }
        finishPick(null, null);
    }

    private void directoryFailed(DirectorySelection selection, Throwable failure) {
        if (!directoryActive(selection)) return;
        String message = directoryMessage(failure);
        directorySelection = null; releaseDirectory(selection);
        pickDialog = new AlertDialog.Builder(this).setTitle(words("未完成导入", "Import not completed"))
                .setMessage(message)
                .setPositiveButton(words("确定", "OK"), (dialog, which) -> finishPick(null, null))
                .setOnCancelListener(dialog -> finishPick(null, null)).show();
    }

    private void showDirectory(DirectorySelection selection) {
        if (!directoryActive(selection)) return;
        directoryBusy(selection);
        String parent = selection.ids.get(selection.ids.size() - 1);
        directoryExecute(selection, () -> {
            try {
                List<DirectoryImport.Entry> listed = selection.tree.children(parent);
                ArrayList<DirectoryImport.Entry> entries = new ArrayList<>();
                for (DirectoryImport.Entry entry : listed) {
                    if (entry.directory) entries.add(entry);
                    else try { ImportStore.checkedName(entry.name); entries.add(entry); } catch (IOException unsupported) { /* Not a document choice. */ }
                }
                // Stable, exact names are used for lookup; UI sorting never
                // changes case or normalizes provider identifiers.
                entries.sort(Comparator.comparing((DirectoryImport.Entry entry) -> !entry.directory).thenComparing(entry -> entry.name));
                runOnUiThread(() -> {
                    if (!directoryActive(selection)) return;
                    directoryIdle(selection);
                    selection.dialog.dismiss();
                    boolean up = selection.ids.size() > 1;
                    String[] labels = new String[entries.size() + (up ? 1 : 0)];
                    if (up) labels[0] = words("上一级", "Parent folder");
                    for (int at = 0; at < entries.size(); at++) labels[at + (up ? 1 : 0)] = entries.get(at).name
                            + (entries.get(at).directory ? words("（目录）", " (folder)") : "");
                    String title = selection.path.isEmpty() ? words("选择文档", "Choose document") : selection.path.get(selection.path.size() - 1);
                    AlertDialog.Builder builder = new AlertDialog.Builder(this).setTitle(title)
                            .setNegativeButton(words("取消", "Cancel"), (dialog, which) -> cancelDirectory())
                            .setOnCancelListener(dialog -> cancelDirectory());
                    if (labels.length == 0) builder.setMessage(words("此目录没有可导入的 Markdown 或 TXT。", "No supported Markdown or TXT documents in this folder."));
                    else builder.setItems(labels, (dialog, which) -> {
                        if (!directoryActive(selection)) return;
                        if (up && which == 0) {
                            selection.ids.remove(selection.ids.size() - 1); selection.path.remove(selection.path.size() - 1);
                            showDirectory(selection); return;
                        }
                        DirectoryImport.Entry entry = entries.get(which - (up ? 1 : 0));
                        if (entry.directory) {
                            if (selection.path.size() + 1 >= DirectoryImport.MAX_DEPTH) { directoryFailed(selection, DirectoryImport.failure("directory_import_budget")); return; }
                            selection.ids.add(entry.id); selection.path.add(entry.name); showDirectory(selection);
                        } else importDirectory(selection, entry);
                    });
                    selection.dialog = builder.create(); selection.dialog.show();
                });
            } catch (Exception | LinkageError failure) { runOnUiThread(() -> directoryFailed(selection, failure)); }
        });
    }

    private void importDirectory(DirectorySelection selection, DirectoryImport.Entry entry) {
        ArrayList<String> path = new ArrayList<>(selection.path); path.add(entry.name);
        directoryBusy(selection);
        directoryExecute(selection, () -> {
            try {
                DirectoryImport.Result result = app().importDirectoryDocument(selection.tree, path, entry.id, selection.permitted::get);
                runOnUiThread(() -> {
                    if (!directoryActive(selection)) return;
                    directoryIdle(selection);
                    selection.dialog.dismiss(); showImportedCopy(selection, result);
                });
            } catch (Exception | LinkageError failure) { runOnUiThread(() -> directoryFailed(selection, failure)); }
        });
    }

    private void showImportedCopy(DirectorySelection selection, DirectoryImport.Result result) {
        String message = words("应用内副本已保留，包含 " + result.images + " 张本地图片。原件未修改。", "The app copy is retained with " + result.images + " local images. Originals are unchanged.");
        if (result.remoteImages > 0) message += words("\n另有 " + result.remoteImages + " 个网络图片引用未下载，离线时可能不可用。", "\n" + result.remoteImages + " remote image references were not downloaded and may be unavailable offline.");
        if (!result.originConfirmed) message += words("\n来源登记未确认；打开后会显示来源未确认，不会重新登记。", "\nOrigin registration is unconfirmed. Opening retains that status and does not register it again.");
        selection.dialog = new AlertDialog.Builder(this).setTitle(words("打开副本", "Open copy"))
                .setMessage(message)
                .setPositiveButton(words("打开", "Open"), (dialog, which) -> { if (directoryActive(selection)) finishPick(result.document.toString(), null); })
                .setNegativeButton(words("取消", "Cancel"), (dialog, which) -> cancelDirectory())
                .setOnCancelListener(dialog -> cancelDirectory()).create();
        selection.dialog.show();
    }

    private void showRetainedImports() {
        DirectorySelection selection = new DirectorySelection(); directorySelection = selection;
        showRetainedPage(selection);
    }

    private void showRetainedPage(DirectorySelection selection) {
        directoryBusy(selection);
        // Recovery reads only app-owned files. A stalled external provider must
        // not make a previously completed private copy unreachable.
        app().worker.execute(() -> {
            try {
                if (!selection.permitted.get()) return;
                if (selection.recoveries == null) selection.recoveries = app().retainedDirectoryImports();
                DirectoryImport.RecoveryPage page = app().retainedDirectoryImports(selection.recoveries, selection.permitted::get);
                List<DirectoryImport.Result> retained = page.copies;
                runOnUiThread(() -> {
                    if (!directoryActive(selection)) return;
                    directoryIdle(selection);
                    selection.dialog.dismiss();
                    AlertDialog.Builder builder = new AlertDialog.Builder(this).setTitle(words("保留副本", "Retained copies"))
                            .setNegativeButton(words("取消", "Cancel"), (dialog, which) -> cancelDirectory())
                            .setOnCancelListener(dialog -> cancelDirectory());
                    if (retained.isEmpty()) builder.setMessage(words("没有可核验的完整导入副本。已有数据不会因此删除。", "No complete import copy could be verified. Existing data is retained."));
                    else {
                        String[] labels = new String[retained.size()];
                        for (int at = 0; at < retained.size(); at++) labels[at] = retained.get(at).document.getFileName().toString() + " · " + (at + 1);
                        builder.setItems(labels, (dialog, which) -> showImportedCopy(selection, retained.get(which)));
                    }
                    if (page.more) builder.setNeutralButton(words("更多", "More"), (dialog, which) -> showRetainedPage(selection));
                    selection.dialog = builder.create(); selection.dialog.show();
                });
            } catch (Exception failure) { runOnUiThread(() -> directoryFailed(selection, failure)); }
        });
    }

    private static String directoryMessage(Throwable failure) {
        String code = failure.getMessage() == null ? "" : failure.getMessage();
        String message;
        switch (code) {
            case "directory_import_membership_unverified": message = words("此文件提供方无法核验所选目录的子树范围，请改用单文件导入。", "This provider cannot verify the selected folder's subtree. Use single-file import instead."); break;
            case "directory_import_permission": message = words("未获得所选目录的读取权限。", "Read access to the selected folder was not granted."); break;
            case "directory_import_missing_image": message = words("找不到引用图片，请授权文档和图片所在的共同目录。", "A referenced image is missing. Choose the shared parent folder of the document and its images."); break;
            case "directory_import_changed": message = words("读取期间原文件或图片已变化，请重新选择。", "The source document or an image changed during reading. Select it again."); break;
            case "directory_import_budget": message = words("超过导入上限：合计 32 MiB、单图 8 MiB、最多 64 张图片。", "Import limit exceeded: 32 MiB total, 8 MiB per image and 64 images."); break;
            case "directory_import_invalid_image": message = words("图片已损坏，或内容与文件格式不符。未导入不完整副本。", "An image is damaged or its contents do not match its file format. An incomplete copy was not imported."); break;
            case "directory_import_unsupported_image": message = words("暂不支持此图片格式或内容；WebP 暂不可导入。请先转换为 PNG、JPEG 或 GIF。", "This image format or content is not supported. WebP import is temporarily unavailable. Convert it to PNG, JPEG or GIF first."); break;
            case "directory_import_encoding": message = words("无法无损解析文档或图片路径的编码。请检查编码，或另存 UTF-8 副本后重试。", "The document or image-path encoding cannot be decoded losslessly. Check its encoding or save a UTF-8 copy and try again."); break;
            case "directory_import_references": message = words("无法完整解析图片引用，请检查 HTML 图片或编码路径。未导入不完整副本。", "Image references could not be fully parsed. Check HTML images or encoded paths. An incomplete copy was not imported."); break;
            case "directory_import_analysis_failed": message = words("无法完成文档与图片的解析校验，请稍后重试。", "Document and image analysis could not be completed. Try again later."); break;
            case "directory_import_ambiguous": message = words("文件提供方返回了重复名称或不明确的文件身份。", "The provider returned duplicate names or ambiguous file identities."); break;
            case "directory_import_scope": message = words("引用超出所选目录，或路径不受支持。", "A reference is outside the selected folder or uses an unsupported path."); break;
            case "directory_import_cancelled": message = words("导入已取消。", "Import was canceled."); break;
            case "directory_import_reader_busy": message = words("上一次目录读取尚未退出。其他功能仍可使用；请稍后重试或重启应用。", "The previous folder read has not ended. Other app features remain available. Retry later or restart the app."); break;
            case "directory_import_provider_unresponsive": message = words("文件提供方未响应，已请求取消；后台读取可能尚未终止。请稍后重试或重启应用。", "The provider is not responding. Cancellation was requested, but the background read may still be running. Retry later or restart the app."); break;
            default: message = words("无法完整解析或核验文档与图片。", "The document and images could not be fully parsed or verified."); break;
        }
        return message + words("\n原件和草稿仍保留；完整落盘的副本可从“保留副本”恢复。", "\nOriginals and drafts are retained. Completed copies can be opened from Retained copies.");
    }

    private void confirmCopy(Runnable accepted, Runnable cancelled) {
        new AlertDialog.Builder(this).setTitle("导入文件副本")
                .setMessage("Markdown 或 TXT 文件会复制到 ReadMD 应用内。编辑和保存只修改这个副本，不会写回所选原文件。卸载应用会删除副本。")
                .setPositiveButton("导入副本", (dialog, which) -> accepted.run())
                .setNegativeButton("取消", (dialog, which) -> cancelled.run())
                .setOnCancelListener(dialog -> cancelled.run()).show();
    }

    @Override protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        DocumentPickerState.Ticket ticket = documentPickers.take(requestCode);
        if (ticket != null) {
            // A stale native result is discarded without touching the new page's pending request.
            if (!documentPickers.current(ticket, pendingPick, pendingToken) || !trustedPage()) return;
            Uri uri = resultCode == RESULT_OK && data != null ? data.getData() : null;
            if (uri == null) { finishPick(null, null); return; }
            if (ticket.kind == PICK_DOCUMENT_TREE) {
                DirectorySelection selection = new DirectorySelection(); directorySelection = selection;
                try {
                    selection.tree = new AndroidDocumentTree(getContentResolver(), uri, data.getFlags(), selection.permitted::get);
                    selection.ids.add(selection.tree.root()); showDirectory(selection);
                } catch (Exception failure) { directoryFailed(selection, failure); }
            } else {
                app().worker.execute(() -> {
                    try {
                        String path = app().importDocument(uri);
                        runOnUiThread(() -> { if (documentPickers.current(ticket, pendingPick, pendingToken)) finishPick(path, null); });
                    } catch (Exception error) {
                        runOnUiThread(() -> { if (documentPickers.current(ticket, pendingPick, pendingToken)) finishPick(null, safeMessage(error)); });
                    }
                });
            }
            return;
        }
        if (requestCode == DocumentExport.CREATE_DOCUMENT) {
            if (documentExport != null) documentExport.result(resultCode, data);
        } else if (requestCode == PICK_WEB_FILE) {
            Uri[] values = WebChromeClient.FileChooserParams.parseResult(resultCode, data);
            if (values != null) for (Uri value : values) {
                if (!"content".equals(value.getScheme())) { values = null; break; }
            }
            finishWebFile(values);
        }
    }

    private void finishWebFile(Uri[] result) {
        if (webFileCallback != null) webFileCallback.onReceiveValue(trustedPage() ? result : null);
        webFileCallback = null;
        deliverIncoming();
    }

    private void finishPick(String path, String error) {
        if (pickDialog != null) { pickDialog.dismiss(); pickDialog = null; }
        DirectorySelection selection = directorySelection; directorySelection = null;
        if (selection != null) {
            releaseDirectory(selection);
        }
        if (pendingPick != null && trustedPage() && bridgeToken.equals(pendingToken)) reply(pendingPick, path, error);
        pendingPick = null; pendingToken = null;
        deliverIncoming();
    }

    private void reply(String id, String path, String error) {
        if (!trustedPage()) return;
        String result = path == null ? "null" : "{path:" + JSONObject.quote(path) + ",browserCopy:true}";
        web.evaluateJavascript("window.__readmdAndroidReply?.(" + JSONObject.quote(id) + "," + result + ","
                + (error == null ? "null" : JSONObject.quote(error)) + ");", null);
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        setIntent(intent);
        receive(intent);
        deliverIncoming();
    }

    private void receive(Intent intent) {
        if (intent == null || incoming.size() >= 8) return;
        Uri uri = null;
        if (Intent.ACTION_VIEW.equals(intent.getAction())) uri = intent.getData();
        if (Intent.ACTION_SEND.equals(intent.getAction())) {
            uri = Build.VERSION.SDK_INT >= 33 ? intent.getParcelableExtra(Intent.EXTRA_STREAM, Uri.class)
                    : intent.getParcelableExtra(Intent.EXTRA_STREAM);
        }
        if (uri != null && "content".equals(uri.getScheme())) incoming.add(uri);
    }

    private void deliverIncoming() {
        if (isDestroyed() || !trustedPage() || pendingPick != null || incomingBusy || webFileCallback != null || exporting() || incoming.isEmpty()) return;
        Uri uri = incoming.removeFirst();
        incomingBusy = true;
        confirmCopy(() -> app().worker.execute(() -> {
            try {
                String path = app().importDocument(uri);
                runOnUiThread(() -> {
                    if (trustedPage() && !isDestroyed()) web.evaluateJavascript("(async()=>{await window.__readmdSessionReady;await openDocumentPath("
                            + JSONObject.quote(path) + ",{browserCopy:true});})().catch(()=>showToast('无法打开导入副本'));", null);
                    incomingBusy = false; deliverIncoming();
                });
            } catch (Exception error) {
                runOnUiThread(() -> {
                    if (!isDestroyed()) Toast.makeText(this, safeMessage(error), Toast.LENGTH_LONG).show();
                    incomingBusy = false; deliverIncoming();
                });
            }
        }), () -> { incomingBusy = false; deliverIncoming(); });
    }

    private static String safeMessage(Throwable error) {
        return error instanceof java.io.IOException || error instanceof SecurityException
                ? (error.getMessage() == null ? "无法读取所选文件" : error.getMessage()) : "操作失败";
    }

    @Override protected void onDestroy() {
        pageReady = false;
        invalidateDocumentPick();
        if (documentExport != null) { documentExport.reset(); documentExport = null; }
        if (webFileCallback != null) { webFileCallback.onReceiveValue(null); webFileCallback = null; }
        if (web != null) { web.stopLoading(); web.destroy(); web = null; }
        super.onDestroy();
        // Android owns process shutdown. A configuration change must keep the kernel alive.
    }
}
