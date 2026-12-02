'use strict';
// iOS provider transactions extend the existing editor action boundary.
// Load after preview.js and review.js; desktop/Android keep their save path.
window.ReadMDProviderSave = (() => {
  // The native iOS scope bridge identifies the original-document save flow.
  // Android private copies and desktop saves keep their existing writer path.
  const providerDocumentSaves = new WeakMap();
  const rejectionCandidates = new Set([
    'encoding_unrepresentable', 'unsupported_encoding', 'review_not_authorized', 'review_save_conflict',
    'review_needs_recovery', 'rename_recovery_pending', 'review_stale_generation', 'review_stale_revision',
    'review_budget', 'cancelled', 'review_invalid_request', 'review_not_found', 'review_save_in_progress', 'review_call_conflict',
    'provider_save_budget', 'provider_save_encoding_change_unsupported', 'provider_save_encoding_not_lossless',
    'provider_save_mixed_line_endings_unsupported', 'provider_save_math_migration_unsupported', 'provider_save_resources_unsupported',
    'provider_save_target_unsupported', 'provider_save_same_path_required', 'provider_save_operation_id_required', 'provider_save_review_required',
    'provider_save_atomic_replace_unavailable', 'provider_save_cross_volume_unsupported',
    'document_operation_identity_changed', 'document_operation_revision_changed', 'document_operation_unavailable',
    'document_operation_unsupported', 'document_operation_busy'
  ]);
  function isIosOriginalSave(snapshot) {
    return Boolean(snapshot.path && snapshot.tab?.browserCopy !== true && window.webkit?.messageHandlers?.readmdDocumentAccess);
  }
  function providerSaveReceipt(snapshot, result) {
    // Private staging cleanup is separate from publication proof. Its fields
    // neither establish nor invalidate a receipt and are never rendered here.
    const receipt = result?.provider_save, review = result?.review, expected = snapshot.review_session;
    return Boolean(expected?.document_id && result?.ok === true && result.saved === true && receipt?.verified === true &&
      receipt.phase === 'complete' && receipt.operation_id === snapshot.provider_operation_id &&
      result.document_id === expected.document_id && review?.document_id === expected.document_id &&
      Number.isSafeInteger(review.generation) && review.generation >= expected.generation &&
      Number.isSafeInteger(review.review_revision) && review.review_revision >= expected.review_revision && Array.isArray(review.changes) &&
      typeof result.revision === 'string' && result.revision && typeof result.saved_content === 'string' &&
      typeof result.encoding === 'string' && result.encoding === snapshot.encoding &&
      window.ReadMDReview.lf(review.content) === review.content && window.ReadMDReview.lf(result.saved_content) === review.content &&
      (snapshot.providerRestored ? window.ReadMDReview.lf(snapshot.content) === review.content : result.saved_content === snapshot.content));
  }
  function providerSaveNotice() {
    showToast(window.ReadMDReview.providerMessage(), 8000);
  }
  const chinese = () => /^zh/i.test(window.i18n?.currentLang || 'zh');
  const readable = text => typeof text === 'string' && text.trim() && !/\{[\w.-]+\}/.test(text);
  function providerText(key, params = {}) {
    const text = window.i18n?.t(key, params);
    return text !== key && readable(text) ? text : '';
  }
  function invalidResponseMessage() {
    return providerText('audit.invalidResponse') || (chinese() ? '服务返回的数据无效。' : 'The service returned an invalid response.');
  }
  function providerSaveFailure(detail) {
    const error = readable(detail) ? detail : invalidResponseMessage();
    showToast(providerText('toast.saveFailed', { error }) || (chinese() ? '保存失败：' : 'Save failed: ') + error, 6000);
  }
  function recoveryFailureMessage() {
    const error = chinese() ? '未能确认草稿保存成功' : 'Could not confirm that the draft was retained';
    return providerText('storage.recoveryFailed', { error }) || (chinese()
      ? '无法确认草稿已保留。请保持文档打开后重试。'
      : 'Draft retention could not be confirmed. Keep this document open and retry.');
  }
  function providerRejectionMessage(code) {
    const words = {
      provider_save_cross_volume_unsupported: [
        '原件位于其他存储卷，当前无法安全保存回原处。修改和审阅已保留，可另存副本。',
        'The original is on a different storage volume and cannot be safely saved in place. Draft and review are retained; export a copy.'
      ],
      provider_save_resources_unsupported: [
        '当前原件、草稿或审阅历史包含图片等资源，暂不支持安全写回。修改和审阅已保留，请保持文档打开，也可另存草稿副本。',
        'The original, draft or review history contains resources that this save flow cannot safely write back. Draft and review are retained; keep the document open or export a draft copy.'
      ]
    };
    const fallback = words[code];
    return fallback ? providerText('error.' + code) || fallback[chinese() ? 0 : 1] : '';
  }
  function providerErrorDetail(result) {
    const code = result?.error_code;
    const specific = providerRejectionMessage(code);
    if (specific) return specific;
    // Reuse the established code aliases, without reflecting server paths or
    // arbitrary error text into the UI. A template still needing parameters
    // is not a complete user message.
    const message = typeof apiMessage === 'function' ? apiMessage({ error_code: code }, 'audit.invalidResponse') : providerText('error.' + code);
    return readable(message) ? message : invalidResponseMessage();
  }
  async function refreshProviderBookmark(snapshot, result, scope) {
    let pin;
    try {
      const native = window.webkit?.messageHandlers?.readmdDocumentAccess;
      if (!providerSaveReceipt(snapshot, result) || typeof native?.postMessage !== 'function') return false;
      if (!scope) {
        if (!window.ReadMDDocumentAccess?.acquire) return false;
        pin = await window.ReadMDDocumentAccess.acquire(snapshot.path);
      }
      if ((scope || pin)?.path !== snapshot.path) return false;
      // The native side independently verifies this completed operation and
      // the current file identity. A path alone cannot create an authorization.
      const outcome = await native.postMessage({ action: 'refresh_after_save', path: snapshot.path,
        document_id: snapshot.review_session.document_id, operation_id: snapshot.provider_operation_id });
      return outcome?.refreshed === true && (outcome.reselect_required === undefined || outcome.reselect_required === false);
    } catch (_) { return false; }
    finally {
      try { await pin?.release(); } catch (_) { /* Bookmark maintenance cannot invalidate a completed save. */ }
    }
  }
  function bookmarkReselectNotice() {
    showToast(chinese() ? '原件已保存，下次打开时需重新选择原文件。'
      : 'The original was saved. Select the original file again next time you open it.', 8000);
  }
  function providerAbortedReceipt(snapshot, result) {
    const receipt = result?.provider_save;
    return Boolean(result?.ok === false && result.saved === false && result.error_code === 'provider_save_aborted' &&
      result.document_id === snapshot.review_session?.document_id && result.review?.document_id === result.document_id &&
      receipt?.operation_id === snapshot.provider_operation_id && receipt.phase === 'aborted' &&
      receipt.retained === true && receipt.can_retry_write === false && receipt.verified === false);
  }
  function preparedProviderStatus(marker, result) {
    const receipt = result?.provider_save;
    return Boolean(result?.ok === false && result.saved === false && result.error_code === 'provider_save_recovery_pending' &&
      result.document_id === marker.document_id && receipt?.operation_id === marker.operation_id && receipt.phase === 'prepared' &&
      receipt.retained === true && receipt.can_retry_write === false && receipt.verified === false);
  }
  async function providerSaveQuery(marker, action = 'provider_save_status') {
    const response = await apiFetch('/api/review', { method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ action,
        document_id: marker.document_id, operation_id: marker.operation_id }) });
    const result = await response.json();
    if (!result || typeof result !== 'object') throw new Error(window.i18n.t('audit.invalidResponse'));
    return result;
  }
  function restoredProviderSnapshot(tab, marker) {
    const review = window.ReadMDReview.snapshot(tab);
    if (!review || review.document_id !== marker.document_id) return null;
    return { tab, id: tab.id, started: Date.now(), path: tab.path, content: review.content, original: tab.original,
      name: tab.name, encoding: tab.encoding || review.encoding || 'utf-8', mtime: tab.mtime,
      revision: tab.revision, assets: tab.webAssets || [], recoveryKey: tab.recoveryKey,
      review_session: { document_id: review.document_id, generation: review.generation, review_revision: review.review_revision },
      provider_operation_id: marker.operation_id, providerRestored: true };
  }
  async function applyProviderSaveResult(snapshot, result, options = {}, scope) {
    const marker = window.ReadMDReview.providerSave(snapshot.tab);
    if (!marker || marker.operation_id !== snapshot.provider_operation_id || marker.document_id !== snapshot.review_session?.document_id ||
        !state.tabs.includes(snapshot.tab) || snapshot.tab.path !== snapshot.path) return false;
    // Any server marker is evidence of a durable record. Even a later missing
    // status cannot revive the earlier rejection's permission to release it.
    if (result?.provider_save) snapshot.providerPrepublicationRejected = false;
    if (providerSaveReceipt(snapshot, result)) {
      const refreshed = await refreshProviderBookmark(snapshot, result, scope);
      // Bookmark I/O can outlive the visible tab. It cannot retarget a later
      // document or use that document's editor state as a save acknowledgement.
      const current = window.ReadMDReview.providerSave(snapshot.tab);
      if (!state.tabs.includes(snapshot.tab) || snapshot.tab.path !== snapshot.path ||
          current?.operation_id !== snapshot.provider_operation_id || current.document_id !== snapshot.review_session.document_id) return false;
      // After restart, only the backend's final receipt supplies the exact EOL
      // source. The current draft remains separate and can contain newer input.
      if (snapshot.providerRestored) snapshot.content = result.saved_content;
      const committed = await commitDocumentSave(snapshot, snapshot.path, result, options);
      window.ReadMDReview.finishProviderSave(snapshot.tab, snapshot.provider_operation_id);
      providerDocumentSaves.delete(snapshot.tab);
      if (!refreshed) bookmarkReselectNotice();
      return committed;
    }
    if (providerAbortedReceipt(snapshot, result) && window.ReadMDReview.providerAborted(snapshot.tab, snapshot.provider_operation_id, result.review)) {
      providerDocumentSaves.delete(snapshot.tab);
      showToast(chinese() ? '尚未发布的保存已结束；原件未写入，草稿和审阅已保留，可继续编辑或另存副本。'
        : 'The unpublished save was ended without writing the original. Draft and review are retained; continue editing or export a copy.', 8000);
      return false;
    }
    if (result?.error_code === 'provider_save_not_found' && !result.provider_save && snapshot.providerPrepublicationRejected) {
      // A completed, explicit write-before-publication rejection plus no record
      // can end an attempt. Not-found alone cannot rule out a still-running POST.
      window.ReadMDReview.finishProviderSave(snapshot.tab, snapshot.provider_operation_id);
      providerDocumentSaves.delete(snapshot.tab);
      providerSaveFailure(snapshot.providerPrepublicationMessage || providerRejectionMessage(snapshot.providerPrepublicationCode));
      return false;
    }
    const returned = result?.provider_save;
    window.ReadMDReview.retainProviderSave(snapshot.tab, snapshot.provider_operation_id,
      returned?.operation_id === snapshot.provider_operation_id && returned.phase !== 'complete' ? returned : undefined);
    providerSaveNotice(); return false;
  }
  async function resumeProviderDocumentSave(tab, options = {}) {
    const marker = window.ReadMDReview?.providerSave(tab);
    if (!marker || !state.tabs.includes(tab)) return false;
    const held = providerDocumentSaves.get(tab);
    if (held?.inFlight) return false;
    if (held?.checking) return held.checking;
    const snapshot = held?.snapshot || restoredProviderSnapshot(tab, marker);
    if (!snapshot) return false;
    const attempt = held || { snapshot }; providerDocumentSaves.set(tab, attempt);
    const work = (async () => {
      let access;
      window.ReadMDReview.providerChecking(tab, true);
      try {
        if (!window.ReadMDRecovery || await window.ReadMDRecovery.flush() !== true) throw new Error(recoveryFailureMessage());
        let result = await providerSaveQuery(marker);
        if (['complete', 'aborted'].includes(result?.provider_save?.phase) || result?.error_code === 'provider_save_not_found') return await applyProviderSaveResult(snapshot, result, options, access);
        if (options.reconcile) {
          if (preparedProviderStatus(marker, result)) {
            // This explicit verification may end an existing Prepared intent.
            // CAS decides any race with publication. A lost abort response can
            // only be recovered by querying this same operation's tombstone.
            try { result = await providerSaveQuery(marker, 'provider_save_abort_prepared'); }
            catch (_) { result = await providerSaveQuery(marker); }
            return await applyProviderSaveResult(snapshot, result, options, access);
          }
          if (!window.webkit?.messageHandlers?.readmdDocumentAccess || !window.ReadMDDocumentAccess?.acquire) throw new Error(window.i18n.t('audit.invalidResponse'));
          access = await window.ReadMDDocumentAccess.acquire(snapshot.path);
          if (access.path !== snapshot.path) throw new Error(window.i18n.t('audit.invalidResponse'));
          result = await providerSaveQuery(marker, 'provider_save_reconcile');
        }
        return await applyProviderSaveResult(snapshot, result, options, access);
      } catch (_) {
        window.ReadMDReview.retainProviderSave(tab, marker.operation_id); providerSaveNotice(); return false;
      } finally {
        await access?.release(); window.ReadMDReview.providerChecking(tab, false);
      }
    })();
    attempt.checking = work;
    try { return await work; } finally { if (attempt.checking === work) attempt.checking = null; }
  }

  async function saveIosOriginalSnapshot(snapshot, options) {
    let access, attempt, registered = false;
    try {
      if (!snapshot.review_session?.document_id || !window.ReadMDDocumentAccess?.acquire || !window.ReadMDRecovery) throw new Error(window.i18n.t('audit.invalidResponse'));
      if (await window.ReadMDRecovery.flush() !== true) throw new Error(recoveryFailureMessage());
      access = await window.ReadMDDocumentAccess.acquire(snapshot.path);
      if (access.path !== snapshot.path || !state.tabs.includes(snapshot.tab) || snapshot.tab.path !== snapshot.path) throw new Error(window.i18n.t('audit.invalidResponse'));
      snapshot.provider_operation_id = 'provider-' + window.crypto.randomUUID();
      const marker = window.ReadMDReview.beginProviderSave(snapshot.tab, snapshot.provider_operation_id, snapshot.review_session);
      if (!marker || marker.document_id !== snapshot.review_session.document_id) throw new Error(window.i18n.t('audit.invalidResponse'));
      registered = true; attempt = { snapshot, inFlight: true }; providerDocumentSaves.set(snapshot.tab, attempt);
      let result;
      try {
        const response = await apiFetch('/api/save', { method: 'POST', headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ path: snapshot.path, content: snapshot.content, encoding: snapshot.encoding,
            expected_mtime: snapshot.mtime, expected_revision: snapshot.revision || null, assets: snapshot.assets,
            review_session: snapshot.review_session, provider_operation_id: snapshot.provider_operation_id }) });
        result = await response.json();
      } catch (_) { /* A lost response only permits a query for this same ID. */ }
      if (providerSaveReceipt(snapshot, result)) return await applyProviderSaveResult(snapshot, result, options, access);
      // A completed error response without a record is only a candidate for
      // release after a same-ID not-found query. Conflict codes can also occur
      // after prepare: the server then returns a durable marker, not this bare
      // rejection. Transport/storage failures alone never authorize release.
      snapshot.providerPrepublicationRejected = result?.ok === false && !result.provider_save &&
        rejectionCandidates.has(result.error_code);
      snapshot.providerPrepublicationCode = snapshot.providerPrepublicationRejected ? result.error_code : null;
      snapshot.providerPrepublicationMessage = snapshot.providerPrepublicationRejected ? providerErrorDetail(result) : null;
      window.ReadMDReview.retainProviderSave(snapshot.tab, snapshot.provider_operation_id,
        result?.provider_save?.operation_id === snapshot.provider_operation_id && result.provider_save.phase !== 'complete' ? result.provider_save : undefined);
      try {
        const status = await providerSaveQuery(marker);
        const saved = await applyProviderSaveResult(snapshot, status, options, access);
        return saved;
      } catch (_) { providerSaveNotice(); return false; }
    } catch (error) {
      if (registered) { window.ReadMDReview.retainProviderSave(snapshot.tab, snapshot.provider_operation_id); providerSaveNotice(); }
      else providerSaveFailure(error.message);
      return false;
    } finally { if (attempt) attempt.inFlight = false; await access?.release(); }
  }

  const maxCopyBytes = 32 * 1024 * 1024;
  function copyEncoding(label) {
    const key = String(label || 'utf-8').trim().toLowerCase().replace(/_/g, '-');
    const aliases = {
      '': 'utf-8', utf8: 'utf-8', 'utf8-sig': 'utf-8-sig', 'utf-8-bom': 'utf-8-sig',
      'utf-16': 'utf-16-le', utf16: 'utf-16-le', 'utf-16le': 'utf-16-le', 'utf-16be': 'utf-16-be',
      cp936: 'gbk', gb2312: 'gbk', 'gb-2312': 'gbk', 'euc-cn': 'gbk', 'x-gbk': 'gbk',
      'big5-hkscs': 'big5', cp950: 'big5', 'windows-1252': 'cp1252',
      latin1: 'latin-1', 'iso-8859-1': 'latin-1', 'iso8859-1': 'latin-1', l1: 'latin-1', 'us-ascii': 'ascii'
    };
    return Object.hasOwn(aliases, key) ? aliases[key] : key;
  }
  function copyLineEnding(text) {
    let lf = false, cr = false, crlf = false;
    for (let at = 0; at < text.length; at++) {
      if (text[at] === '\r') { if (text[at + 1] === '\n') { crlf = true; at++; } else cr = true; }
      else if (text[at] === '\n') lf = true;
    }
    return Number(lf) + Number(cr) + Number(crlf) > 1 ? 'mixed' : crlf ? 'crlf' : cr ? 'cr' : lf ? 'lf' : 'none';
  }
  async function copyDigest(bytes) {
    if (!window.crypto?.subtle) throw new Error(invalidResponseMessage());
    return Array.from(new Uint8Array(await window.crypto.subtle.digest('SHA-256', bytes)), byte => byte.toString(16).padStart(2, '0')).join('');
  }
  async function nativeCopyBlob(frozen, selectedEncoding = null) {
    if (typeof frozen.content !== 'string') throw new Error(invalidResponseMessage());
    const source = new TextEncoder().encode(frozen.content);
    if (source.byteLength > maxCopyBytes) throw new Error(invalidResponseMessage());
    const revision = await copyDigest(source), encoding = selectedEncoding || copyEncoding(frozen.encoding);
    const lineEnding = copyLineEnding(frozen.content), format = /\.txt$/i.test(frozen.name || '') ? 'text' : 'markdown';
    const response = await apiFetch('/api/document/encode-copy', { method: 'POST', headers: {
      'Content-Type': 'application/octet-stream', 'X-ReadMD-Copy-Encoding': encoding,
      'X-ReadMD-Copy-Revision': revision, 'X-ReadMD-Copy-Line-Ending': lineEnding, 'X-ReadMD-Copy-Format': format }, body: source });
    const result = await response.json();
    if (!response.ok || result?.ok !== true) {
      if (result?.error_code === 'encoding_unrepresentable' && encoding !== 'utf-8') {
        const accepted = await confirmAction({ title: window.i18n.t('dialog.encodingTitle'),
          message: window.i18n.t('dialog.encodingMessage', { encoding, char: result.char || '' }),
          confirmText: window.i18n.t('dialog.encodingUseUtf8'), cancelText: window.i18n.t('common.cancel') });
        if (!accepted) return null;
        // The choice applies only to this copy of the same frozen body. The
        // original tab's encoding, live edits and review remain untouched.
        return nativeCopyBlob(frozen, 'utf-8');
      }
      if (['encoding_unrepresentable', 'copy_encoding_not_lossless', 'unsupported_encoding'].includes(result?.error_code)) {
        throw new Error(chinese() ? '当前编码无法无损保存这些内容。草稿和审阅已保留。'
          : 'The current encoding cannot preserve this content without loss. Draft and review are retained.');
      }
      throw new Error(invalidResponseMessage());
    }
    const charset = { 'utf-8-sig': 'utf-8', 'utf-16-le': 'utf-16le', 'utf-16-be': 'utf-16be', cp1252: 'windows-1252', 'latin-1': 'iso-8859-1', ascii: 'us-ascii' }[encoding] || encoding;
    const mime = (format === 'text' ? 'text/plain' : 'text/markdown') + ';charset=' + charset;
    if (result.revision !== revision || result.encoding !== encoding || result.line_ending !== lineEnding || result.format !== format ||
        result.mime !== mime || result.transfer_encoding !== 'base64' || !Number.isSafeInteger(result.size) || result.size < 0 || result.size > maxCopyBytes ||
        typeof result.sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(result.sha256) || typeof result.bytes_base64 !== 'string' ||
        result.bytes_base64.length !== Math.ceil(result.size / 3) * 4 || !/^[A-Za-z0-9+/]*={0,2}$/.test(result.bytes_base64)) throw new Error(invalidResponseMessage());
    const binary = atob(result.bytes_base64), bytes = Uint8Array.from(binary, char => char.charCodeAt(0));
    if (bytes.byteLength !== result.size || await copyDigest(bytes) !== result.sha256) throw new Error(invalidResponseMessage());
    return new Blob([bytes], { type: mime });
  }

  async function saveNativeCopySnapshot(snapshot, options) {
    if (snapshot.tab?.mode === 'office-preview') return false;
    const prepared = snapshot.reviewPrepared === true;
    const frozen = Object.freeze({ ...snapshot, dir: snapshot.dir ?? snapshot.tab?.dir ?? '',
      assets: Array.isArray(snapshot.assets) ? snapshot.assets.map(asset => ({ ...asset })) : [] });
    const head = window.ReadMDReview?.snapshot?.(snapshot.tab) || snapshot.tab?._recoveryReview;
    const review = head ? { document_id: head.document_id, generation: head.generation,
      review_revision: head.review_revision, revision: head.revision } : null;
    try {
      if (typeof window.ReadMDNativeSaveDocument !== 'function') throw new Error(window.i18n.t('audit.invalidResponse'));
      if (frozen.assets.length) {
        const asset = frozen.assets[0];
        const name = String(asset?.reference || asset?.path || '…').split(/[\\/]/).pop();
        throw new Error(window.i18n.t('warn.asset_copy_failed', { name }));
      }
      // A copy owns no original-file reservation or write grant. Even when
      // review edit/flush is blocked by an external inode replacement, retain
      // this exact body and its acknowledged watermark before opening Files.
      if (!window.ReadMDRecovery?.preserveNativeCopy || await window.ReadMDRecovery.preserveNativeCopy(frozen, review) !== true) throw new Error(recoveryFailureMessage());
      const suggested = String(frozen.name || 'document.md').replace(/[\\/]/g, '_');
      const blob = await nativeCopyBlob(frozen);
      if (!blob) return false;
      const outcome = await window.ReadMDNativeSaveDocument(blob, suggested);
      if (!outcome || outcome.canceled) return false;
      if (outcome.saved !== true || outcome.exportedCopy !== true) throw new Error(window.i18n.t('audit.invalidResponse'));
      showToast(window.i18n.t('toast.exportSuccess') + ' · ' + window.i18n.t('storage.draftKept'));
      // A native copy receipt never changes the original identity, review,
      // dirty state or recovery snapshot, including when exit was requested.
      return !options.exitAfterSave;
    } catch (error) { providerSaveFailure(error.message); return false; }
    finally { if (prepared) window.ReadMDReview?.finishSave(snapshot.tab); }
  }

  let installed = false;
  function install() {
    if (installed) return;
    installed = true;
    const originalSave = saveEditOnce, originalCommit = commitDocumentSave, originalSaveAs = saveAsSnapshot;
    saveEditOnce = async function (options = {}) {
      const tab = getActiveTab();
      if (window.ReadMDReview?.providerSave(tab)) return resumeProviderDocumentSave(tab, { ...options, reconcile: true });
      if (!isIosOriginalSave({ tab, path: tab?.path || state.file })) return originalSave.call(this, options);
      const reviewSession = window.ReadMDReview ? await ReadMDReview.prepareSave(tab) : null;
      if (reviewSession === false) return false;
      if (getActiveTab() !== tab || !state.editing) { window.ReadMDReview?.finishSave(tab); return false; }
      const snapshot = documentSaveSnapshot();
      snapshot.review_session = reviewSession; snapshot.reviewPrepared = true;
      try { return await saveIosOriginalSnapshot(snapshot, options); }
      finally { window.ReadMDReview?.finishSave(tab); }
    };
    commitDocumentSave = function (snapshot, path, result, options) {
      if (snapshot.provider_operation_id && !providerSaveReceipt(snapshot, result)) return Promise.resolve(false);
      return originalCommit.call(this, snapshot, path, result, options);
    };
    saveAsSnapshot = async function (snapshot, options = {}) {
      if (!hasPy && (window.READMD_MOBILE || typeof window.ReadMDNativeSaveDocument === 'function')) return saveNativeCopySnapshot(snapshot, options);
      return originalSaveAs.call(this, snapshot, options);
    };
  }
  return { install, resume: resumeProviderDocumentSave };
})();
window.ReadMDProviderSave.install();
