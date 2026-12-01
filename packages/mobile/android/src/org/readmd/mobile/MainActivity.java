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
import java.util.Collections;
import java.util.Set;

/** One shared frontend, with its existing sidebar; no native bottom navigation. */
public final class MainActivity extends Activity {
    private static final int PICK_DOCUMENT = 10;
    private static final int PICK_WEB_FILE = 11;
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
        confirmCopy(() -> {
            Intent picker = new Intent(Intent.ACTION_OPEN_DOCUMENT);
            picker.addCategory(Intent.CATEGORY_OPENABLE);
            picker.setType("*/*");
            picker.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            try { startActivityForResult(picker, PICK_DOCUMENT); }
            catch (ActivityNotFoundException error) { finishPick(null, "系统文件选择器不可用"); }
        }, () -> finishPick(null, null));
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
        if (requestCode == DocumentExport.CREATE_DOCUMENT) {
            if (documentExport != null) documentExport.result(resultCode, data);
        } else if (requestCode == PICK_WEB_FILE) {
            Uri[] values = WebChromeClient.FileChooserParams.parseResult(resultCode, data);
            if (values != null) for (Uri value : values) {
                if (!"content".equals(value.getScheme())) { values = null; break; }
            }
            finishWebFile(values);
        } else if (requestCode == PICK_DOCUMENT && pendingPick != null) {
            Uri uri = resultCode == RESULT_OK && data != null ? data.getData() : null;
            if (uri == null) { finishPick(null, null); return; }
            app().worker.execute(() -> {
                try {
                    String path = app().importDocument(uri);
                    runOnUiThread(() -> finishPick(path, null));
                } catch (Exception error) { runOnUiThread(() -> finishPick(null, safeMessage(error))); }
            });
        }
    }

    private void finishWebFile(Uri[] result) {
        if (webFileCallback != null) webFileCallback.onReceiveValue(trustedPage() ? result : null);
        webFileCallback = null;
        deliverIncoming();
    }

    private void finishPick(String path, String error) {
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
        if (documentExport != null) { documentExport.reset(); documentExport = null; }
        if (webFileCallback != null) { webFileCallback.onReceiveValue(null); webFileCallback = null; }
        if (web != null) { web.stopLoading(); web.destroy(); web = null; }
        super.onDestroy();
        // Android owns process shutdown. A configuration change must keep the kernel alive.
    }
}
