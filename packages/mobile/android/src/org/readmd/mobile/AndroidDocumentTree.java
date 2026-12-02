package org.readmd.mobile;

import android.content.ContentResolver;
import android.content.Intent;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.net.Uri;
import android.provider.DocumentsContract;
import android.os.CancellationSignal;
import android.os.OperationCanceledException;
import java.io.IOException;
import java.io.InputStream;
import java.io.FilterInputStream;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.function.BooleanSupplier;
import java.util.concurrent.atomic.AtomicReference;
import java.util.concurrent.atomic.AtomicBoolean;

/** Read-only adapter for ONE real ACTION_OPEN_DOCUMENT_TREE result.
 * No URI from JavaScript, filesystem-prefix inference or provider mutation. */
final class AndroidDocumentTree implements DirectoryImport.Tree {
    private final ContentResolver resolver;
    private final Uri selected, rootDocument;
    private final String root;
    private final BooleanSupplier permitted;
    private final Map<String, String> discovered = new HashMap<>();
    private final CancellationSignal cancellation = new CancellationSignal();
    private final AtomicReference<InputStream> active = new AtomicReference<>();

    AndroidDocumentTree(ContentResolver resolver, Uri selected, int grantedFlags, BooleanSupplier permitted) throws IOException {
        if (selected == null || !"content".equals(selected.getScheme()) || selected.getAuthority() == null
                || selected.getQuery() != null || selected.getFragment() != null || !DocumentsContract.isTreeUri(selected)
                || (grantedFlags & Intent.FLAG_GRANT_READ_URI_PERMISSION) == 0)
            throw DirectoryImport.failure("directory_import_permission");
        this.resolver = resolver; this.selected = selected; this.permitted = permitted;
        try {
            root = DocumentsContract.getTreeDocumentId(selected);
            if (root.isEmpty() || root.length() > 32768 || root.indexOf(0) >= 0) throw DirectoryImport.failure("directory_import_scope");
            rootDocument = DocumentsContract.buildDocumentUriUsingTree(selected, root);
            discovered.put(root, "");
        } catch (IllegalArgumentException failure) { throw DirectoryImport.failure("directory_import_scope"); }
    }
    @Override public String root() { return root; }
    private void check(String id) throws IOException {
        if (!permitted.getAsBoolean() || cancellation.isCanceled()) throw DirectoryImport.failure("directory_import_cancelled");
        if (!discovered.containsKey(id)) throw DirectoryImport.failure("directory_import_scope");
    }
    /** Called on the separate bounded cancellation executor. A broken provider
     * may ignore cancellation/close; the app's main worker remains independent. */
    void cancel() {
        try { cancellation.cancel(); } catch (RuntimeException ignored) { /* Still attempt local stream release. */ }
        InputStream stream = active.getAndSet(null);
        if (stream != null) try { stream.close(); } catch (IOException ignored) { /* No source mutation or false completion. */ }
    }
    private void verifyMembership(Uri document) throws IOException {
        try {
            if (!DocumentsContract.isChildDocument(resolver, rootDocument, document))
                throw DirectoryImport.failure("directory_import_membership_unverified");
        } catch (IllegalArgumentException | UnsupportedOperationException unsupported) {
            throw DirectoryImport.failure("directory_import_membership_unverified");
        }
    }
    @Override public List<DirectoryImport.Entry> children(String parent) throws IOException {
        check(parent); List<DirectoryImport.Entry> result = new ArrayList<>();
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(selected, parent);
        String[] columns = {DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
                DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE};
        try (Cursor cursor = resolver.query(children, columns, null, null, null, cancellation)) {
            if (cursor == null) throw DirectoryImport.failure("directory_import_unavailable");
            Set<String> names = new HashSet<>(), ids = new HashSet<>(); int count = 0;
            while (cursor.moveToNext()) {
                check(parent);
                if (++count > DirectoryImport.MAX_CHILDREN) throw DirectoryImport.failure("directory_import_budget");
                String id = cursor.getString(0), name = cursor.getString(1), mime = cursor.getString(2);
                if (name == null || id == null || id.isEmpty() || id.length() > 32768 || id.indexOf(0) >= 0 || id.equals(parent)
                        || !names.add(name) || !ids.add(id)) throw DirectoryImport.failure("directory_import_ambiguous");
                if (!DirectoryImport.supportedSegment(name)) continue;
                Uri document = DocumentsContract.buildDocumentUriUsingTree(selected, id);
                // Keep the system provider's actual subtree check. Providers
                // unable to prove membership are refused rather than guessed.
                verifyMembership(document);
                String relative = discovered.get(parent) + "/" + name;
                String previous = discovered.get(id);
                if (previous != null && !previous.equals(relative)) throw DirectoryImport.failure("directory_import_ambiguous");
                if (discovered.size() >= 4096 && previous == null) throw DirectoryImport.failure("directory_import_budget");
                discovered.put(id, relative);
                long size = cursor.isNull(3) ? -1 : cursor.getLong(3);
                if (size < -1) throw DirectoryImport.failure("directory_import_unavailable");
                result.add(new DirectoryImport.Entry(id, name, DocumentsContract.Document.MIME_TYPE_DIR.equals(mime), size));
            }
        } catch (SecurityException failure) { throw DirectoryImport.failure("directory_import_permission"); }
        catch (OperationCanceledException cancelled) { throw DirectoryImport.failure("directory_import_cancelled"); }
        catch (IllegalArgumentException | UnsupportedOperationException failure) { throw DirectoryImport.failure("directory_import_scope"); }
        return result;
    }
    @Override public InputStream open(String id) throws IOException {
        check(id);
        if (root.equals(id)) throw DirectoryImport.failure("directory_import_scope");
        try {
            Uri document = DocumentsContract.buildDocumentUriUsingTree(selected, id);
            verifyMembership(document);
            AssetFileDescriptor descriptor = resolver.openAssetFileDescriptor(document, "r", cancellation);
            if (descriptor == null) throw DirectoryImport.failure("directory_import_unavailable");
            InputStream input;
            try { input = descriptor.createInputStream(); }
            catch (IOException | RuntimeException failure) { descriptor.close(); throw failure; }
            InputStream owned = new FilterInputStream(input) {
                private final AtomicBoolean closed = new AtomicBoolean();
                @Override public void close() throws IOException {
                    if (closed.compareAndSet(false, true)) try { super.close(); } finally { active.compareAndSet(this, null); }
                }
            };
            if (!active.compareAndSet(null, owned)) { owned.close(); throw DirectoryImport.failure("directory_import_unavailable"); }
            if (!permitted.getAsBoolean() || cancellation.isCanceled()) { owned.close(); throw DirectoryImport.failure("directory_import_cancelled"); }
            return owned;
        } catch (SecurityException failure) { throw DirectoryImport.failure("directory_import_permission"); }
        catch (OperationCanceledException cancelled) { throw DirectoryImport.failure("directory_import_cancelled"); }
        catch (IllegalArgumentException | UnsupportedOperationException failure) { throw DirectoryImport.failure("directory_import_scope"); }
    }
}
