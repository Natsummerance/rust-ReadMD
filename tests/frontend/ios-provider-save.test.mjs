// Offline production-adapter checks: node --test tests/frontend/ios-provider-save.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { createHash, webcrypto } from 'node:crypto';

const read = name => fs.readFileSync(new URL('../../' + name, import.meta.url), 'utf8');
const tabsSource = read('assets/js/core/tabs.js');
const accessSource = tabsSource.slice(tabsSource.indexOf('window.ReadMDDocumentAccess ='), tabsSource.indexOf('\nfunction getActiveTab('));
const previewSource = read('assets/js/editor/preview.js');
const reviewSource = read('assets/js/editor/review.js');
const providerSource = read('assets/js/editor/provider-save.js');
const recoverySource = read('assets/js/features/document-history.js');
const i18nSource = read('assets/js/core/i18n.js');
const stateSource = read('assets/js/core/state.js');
const apiMessageSource = stateSource.slice(stateSource.indexOf('function apiMessage('), stateSource.indexOf('\nfunction setProgress('));
const lf = value => String(value).replace(/\r\n?/g, '\n');
const response = (value, ok = true) => ({ ok, status: ok ? 200 : 409, json: async () => value });
function copyPersistenceCalls(calls) {
  const encoded = calls.filter(call => call.route === '/api/document/encode-copy');
  assert.equal(encoded.length, 1, 'the copy makes one pure frozen-text encoding request');
  assert.deepEqual(Object.keys(encoded[0].body).sort(), ['content', 'encoding', 'format', 'line_ending', 'revision']);
  return calls.filter(call => call.route !== '/api/document/encode-copy');
}
const pending = operation_id => ({ ok: false, saved: false, error_code: 'provider_save_recovery_pending',
  provider_save: { operation_id, phase: 'publication_unknown', retained: true, can_retry_write: false } });
const preparedStatus = (operation_id, document_id) => ({ ...pending(operation_id), document_id,
  provider_save: { operation_id, phase: 'prepared', retained: true, can_retry_write: false, verified: false } });
function abortedReceipt(operation_id, document_id, head) {
  const review = structuredClone(head);
  delete review.path; delete review.save_intent; delete review.provider_save;
  review.recovery = null; review.status = 'ready'; review.last_event_id++;
  return { ok: false, saved: false, error_code: 'provider_save_aborted', document_id,
    provider_save: { operation_id, phase: 'aborted', retained: true, can_retry_write: false, verified: false }, review };
}
const tick = () => new Promise(setImmediate);
const deferred = () => { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; };

function environment({ ios = true, mobile = true, native = true, nativeSave, save, status, resume, language,
  realRecovery = false, reviewEditError, historyRecord, nativeRefresh, copyChoice = 'markdown' } = {}) {
  const area = { value: '', selectionStart: 0, selectionEnd: 0 };
  const nodes = new Map([['edit-area', area]]), listeners = new Map();
  const element = (tag = '') => ({ events: new Map(), dataset: {}, setAttribute() {},
    addEventListener(event, handler) { this.events.set(event, handler); },
    appendChild(node) { nodes.set(node.id, node); }, insertBefore(node) { nodes.set(node.id, node); },
    click() { if (tag === 'a') downloads++; } });
  nodes.set('edit-wrap', element()); nodes.set('statusbar', element());
  const calls = [], toasts = [], checkpoints = [], copies = [], copyChoices = [], timers = [], accessCalls = [], counts = new Map(), heads = new Map(), operations = new Map();
  const state = { tabs: [], activeTabId: '', editing: true, file: '', original: '', fixed: '', encoding: 'utf-8' };
  const history = new Map();
  let failScope = false, flushAllowed = true, copied = 0, downloads = 0, confirms = 0, historySerial = 0;
  const getActiveTab = () => state.tabs.find(tab => tab.id === state.activeTabId);
  const bridge = { async postMessage(request) {
    const { action, path } = request;
    accessCalls.push(structuredClone(request));
    if (action === 'refresh_after_save') {
      assert.deepEqual(Object.keys(request).sort(), ['action', 'document_id', 'operation_id', 'path']);
      assert.equal(counts.get(path), 2, 'bookmark refresh holds a temporary scope pin in addition to the tab scope');
      return nativeRefresh ? nativeRefresh(request, { counts, calls, heads, operations }) : { refreshed: true };
    }
    if (action === 'retain' && failScope) throw new Error('expired scope');
    const before = counts.get(path) || 0;
    assert(action === 'retain' || before > 0, 'native retain/release must balance');
    counts.set(path, before + (action === 'retain' ? 1 : -1));
    return action === 'retain' ? path : null;
  } };
  const head = (tab, content) => ({ document_id: 'review:' + tab.id, generation: 1, review_revision: 1,
    path: tab.path, content: lf(content), revision: 'working:' + tab.id, encoding: tab.encoding,
    disk_revision: 'raw:' + tab.id, saved_revision: 'checkpoint:' + tab.id, last_event_id: 1,
    status: 'ready', recovery: null, save_intent: null, can_undo: true, can_redo: false,
    line_ending: tab.original.includes('\r\n') ? 'crlf' : tab.original.includes('\r') ? 'cr' : 'lf',
    changes: [{ id: 'plain:' + tab.id, from: 0, to: 1, original: 'original passage', replacement: 'pending passage',
      application: 'applied', decision: 'pending' }] });
  const receipt = body => {
    const savedHead = { ...heads.get(body.review_session.document_id), generation: body.review_session.generation + 1,
      review_revision: body.review_session.review_revision + 1, content: lf(body.content) };
    heads.set(savedHead.document_id, savedHead);
    return { ok: true, saved: true, document_id: savedHead.document_id,
      provider_save: { operation_id: body.provider_operation_id, phase: 'complete', verified: true },
      saved_content: body.content, revision: 'disk:saved:' + body.provider_operation_id, encoding: body.encoding,
      mtime: 200, review_edit_steps: [], review: savedHead };
  };
  const context = {
    console, TextEncoder, Uint8Array, Uint32Array, Blob, atob, Map, Set, WeakMap, Promise, crypto: webcrypto,
    state, cmView: null, hasPy: false, py: null, Date,
    setTimeout(fn, ms) { timers.push({ fn, ms }); return timers.length; }, clearTimeout() {}, requestAnimationFrame() {},
    URL: { createObjectURL: () => 'blob:local-copy', revokeObjectURL() {} },
    CustomEvent: class { constructor(type, init) { this.type = type; this.detail = init.detail; } },
    document: { getElementById: id => nodes.get(id) || null,
      addEventListener(event, handler) { listeners.set(event, handler); },
      dispatchEvent(event) { listeners.get(event.type)?.(event); }, createElement: element },
    $: id => nodes.get(id) || null, getActiveTab,
    renderTabsBar() {}, updateUnloadGuard() {}, updateStatus() {}, setFileTitle() {}, addRecent() {},
    syncActiveTabDirty() { const tab = getActiveTab(); if (tab) { tab.content = context.getEditContent(); tab.isDirty = tab.content !== tab.original; } },
    showToast: (...args) => toasts.push(args),
    async renderActiveTab() { activate(getActiveTab()); },
    async confirmAction() { confirms++; return true; },
    async askChoice(title, description, choices) {
      // These existing scenarios exercise the retained single-file copy.
      // Choose it explicitly through the production mobile format boundary.
      assert.deepEqual(Array.from(choices, choice => choice.id), ['markdown', 'zip', 'cancel']);
      copyChoices.push(structuredClone({ title, description, choices }));
      return copyChoice;
    },
    i18n: { currentLang: 'zh-CN', t: key => key },
    addEventListener() {}, dispatchEvent() {},
    READMD_MOBILE: mobile,
    ReadMDTask: { run: (_name, work) => work() },
    ReadMDRecovery: {
      async flush() { calls.push({ route: 'recovery-flush' }); return flushAllowed; },
      async saved(snapshot, tab) { checkpoints.push({ snapshot, tab }); },
      async preserveReviewDraft(tab, content, review) { calls.push({ route: 'preserve-draft', tab, content, review }); return true; },
      async preserveNativeCopy(snapshot, review) { calls.push({ route: 'preserve-copy', snapshot, review }); return flushAllowed; }
    },
    async ReadMDNativeSaveDocument(blob, name) {
      copied++; copies.push({ blob, name });
      return nativeSave ? nativeSave(blob, name) : { saved: true, exportedCopy: true };
    },
    async apiFetch(route, options) {
      const body = route === '/api/document/encode-copy' ? {
        content: Buffer.from(options.body).toString('utf8'), encoding: options.headers['X-ReadMD-Copy-Encoding'],
        revision: options.headers['X-ReadMD-Copy-Revision'], line_ending: options.headers['X-ReadMD-Copy-Line-Ending'], format: options.headers['X-ReadMD-Copy-Format']
      } : options?.body ? JSON.parse(options.body) : undefined; calls.push({ route, body });
      if (route === '/api/document/encode-copy') {
        assert.equal(options.headers['Content-Type'], 'application/octet-stream');
        assert.deepEqual(Buffer.from(options.body), Buffer.from(body.content));
        // Encoding itself is covered by Rust; this fixture speaks the frozen
        // byte protocol without authorizing or resolving an original save.
        assert.equal(body.encoding, 'utf-8');
        const bytes = Buffer.from(body.content), sha256 = createHash('sha256').update(bytes).digest('hex');
        assert.equal(body.revision, sha256);
        return response({ ok: true, format: body.format, revision: body.revision, encoding: body.encoding,
          line_ending: body.line_ending, mime: (body.format === 'text' ? 'text/plain' : 'text/markdown') + ';charset=utf-8',
          transfer_encoding: 'base64', bytes_base64: bytes.toString('base64'), size: bytes.length, sha256 });
      }
      if (route === '/api/documents/history') {
        if (!body) return response({ ok: true, entries: [...history.values()].map(row => row.entry) });
        if (body.op === 'record') {
          if (historyRecord) await historyRecord(body, { history, calls });
          const entry = { id: 'history-' + (++historySerial), doc_key: body.key, path: body.path, name: body.name,
            kind: body.kind, reason: body.reason, context: structuredClone(body.context), created: historySerial, bytes: new TextEncoder().encode(body.content).length };
          if (body.kind === 'draft') for (const [id, row] of history) if (row.entry.doc_key === body.key && row.entry.kind === 'draft') history.delete(id);
          history.set(entry.id, { entry, content: body.content }); return response({ ok: true, entry });
        }
        if (body.op === 'read') return response({ ok: true, ...history.get(body.id) });
        if (body.op === 'clear_draft') {
          for (const [id, row] of history) if (row.entry.doc_key === body.key && row.entry.kind === 'draft') history.delete(id);
          return response({ ok: true });
        }
        assert.fail('unexpected recovery action ' + body.op);
      }
      if (route === '/api/save') {
        assert(!ios || counts.get(body.path) === 2, 'save holds a separate scope pin');
        if (save) return save(body, { calls, counts, heads, operations, receipt, response });
        const value = receipt(body); operations.set(body.provider_operation_id, value); return response(value);
      }
      assert.equal(route, '/api/review');
      if (body.action === 'open') {
        const tab = state.tabs.find(tab => tab.path === body.path);
        const value = head(tab, body.content); heads.set(value.document_id, value); return response(value);
      }
      if (body.action === 'resume') return response(await resume(body, { heads, response, head, state }));
      if (body.action.startsWith('provider_save_')) {
        assert.deepEqual(Object.keys(body).sort(), ['action', 'document_id', 'operation_id']);
        if (status) return status(body, { calls, counts, heads, operations, receipt, response });
        return response(operations.get(body.operation_id) || pending(body.operation_id));
      }
      if (body.action === 'edit') {
        if (reviewEditError) return response({ ok: false, error_code: reviewEditError }, false);
        const before = heads.get(body.document_id); let cursor = 0, next = '';
        for (const edit of body.edits) { next += before.content.slice(cursor, edit.from) + edit.insert; cursor = edit.to; }
        const value = { ...before, content: next + before.content.slice(cursor), review_revision: before.review_revision + 1 };
        heads.set(body.document_id, value); return response(value);
      }
      assert.fail('unexpected review action ' + body.action);
    },
    ...(ios ? { webkit: { messageHandlers: { readmdDocumentAccess: bridge } } } : {})
  };
  if (!native) delete context.ReadMDNativeSaveDocument;
  context.window = context;
  vm.createContext(context);
  if (language) {
    vm.runInContext(i18nSource + '\n' + apiMessageSource, context);
    context.i18n.currentLang = language;
    context.i18n.dict = JSON.parse(read('assets/i18n/' + language + '.json'));
    context.i18n.fallbackDict = JSON.parse(read('assets/i18n/en.json'));
  }
  vm.runInContext(accessSource + '\n' + previewSource + '\n' + reviewSource + '\n' + providerSource, context);
  if (realRecovery) vm.runInContext(recoverySource, context);
  function activate(tab) {
    state.activeTabId = tab.id; state.file = tab.path; state.original = tab.original;
    state.fixed = tab.content; state.encoding = tab.encoding; state.sourceName = tab.name;
    area.value = lf(tab.content);
  }
  async function add(id = 'a', { original = '# source\r\nold\r\n', content = '# source\r\nnew\r\n', encoding = 'utf-8', restore = false, recovery } = {}) {
    const tab = { id, path: '/' + id + '.md', name: id + '.md', mode: 'file', original, content, fixed: content,
      encoding, revision: 'disk:' + id, mtime: 100, isDirty: content !== original, webAssets: [] };
    if (recovery !== undefined) tab._recoveryContent = recovery;
    state.tabs.push(tab); activate(tab);
    const lease = await context.ReadMDDocumentAccess.acquire(tab.path); lease.attach(tab); await lease.release();
    if (restore) await context.ReadMDReview.restore(tab);
    else { context.ReadMDReview.mount(null, tab, lf(content)); await context.ReadMDReview.ensure(tab); }
    return tab;
  }
  return { context, state, area, nodes, calls, toasts, checkpoints, copies, copyChoices, counts, heads, operations, history, receipt, add, activate, accessCalls,
    failScope: value => { failScope = value; }, allowFlush: value => { flushAllowed = value; },
    copied: () => copied, downloads: () => downloads, confirms: () => confirms,
    saves: () => calls.filter(call => call.route === '/api/save'), queries: () => calls.filter(call => call.body?.action?.startsWith('provider_save_')),
    refreshes: () => accessCalls.filter(call => call.action === 'refresh_after_save') };
}

function preparedEnvironment({ abort, query } = {}) {
  return environment({
    save(body, { operations }) {
      const value = preparedStatus(body.provider_operation_id, body.review_session.document_id);
      operations.set(body.provider_operation_id, value); return response(value, false);
    },
    status(body, ctx) {
      if (body.action === 'provider_save_abort_prepared') {
        if (abort) return abort(body, ctx);
        const value = abortedReceipt(body.operation_id, body.document_id, ctx.heads.get(body.document_id));
        ctx.operations.set(body.operation_id, value); ctx.heads.set(body.document_id, value.review);
        return response(value);
      }
      return query ? query(body, ctx) : response(ctx.operations.get(body.operation_id), false);
    }
  });
}

test('iOS original save pins scope and only the matching final receipt commits plain pending review', async () => {
  const f = environment(), tab = await f.add();
  const originalChanges = JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes);
  assert.equal(await f.context.saveEditOnce(), true);
  assert.equal(f.saves().length, 1); assert.match(f.saves()[0].body.provider_operation_id, /^provider-/);
  assert.equal(f.saves()[0].body.content, '# source\r\nnew\r\n');
  assert.equal(f.counts.get(tab.path), 1); assert.equal(tab.isDirty, false);
  assert.equal(f.checkpoints.length, 1); assert.equal(tab.original, '# source\r\nnew\r\n');
  assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes), originalChanges);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.deepEqual(f.refreshes(), [{ action: 'refresh_after_save', path: tab.path,
    document_id: f.saves()[0].body.review_session.document_id, operation_id: f.saves()[0].body.provider_operation_id }]);
  assert.deepEqual(f.accessCalls.slice(-2).map(call => call.action), ['refresh_after_save', 'release']);
});

test('lost final response queries the same operation and never resends the write', async () => {
  const f = environment({ save(body, { receipt, operations }) {
    operations.set(body.provider_operation_id, receipt(body)); throw new Error('lost acknowledgement');
  } }), tab = await f.add();
  assert.equal(await f.context.saveEditOnce(), true);
  assert.equal(f.saves().length, 1); assert.equal(f.queries().length, 1);
  assert.equal(f.queries()[0].body.operation_id, f.saves()[0].body.provider_operation_id);
  assert.equal(tab.isDirty, false); assert.equal(f.counts.get(tab.path), 1);
  assert.equal(f.refreshes().length, 1); assert.equal(f.refreshes()[0].operation_id, f.saves()[0].body.provider_operation_id);
});

const refreshFailures = [
  ['reselect', () => ({ refreshed: false, reselect_required: true, error: '/private/DO-NOT-DISPLAY' })],
  ['rejection', () => { throw new Error('/private/DO-NOT-DISPLAY'); }],
  ['missing reply', () => null],
  ['string flag', () => ({ refreshed: 'true' })],
  ['contradictory flags', () => ({ refreshed: true, reselect_required: true })],
  ['unstructured reply', () => true]
];
for (const language of ['zh-CN', 'en']) for (const [label, nativeRefresh] of refreshFailures) test(`native bookmark ${label} in ${language} preserves the completed save and gives a safe reselection notice`, async () => {
  const f = environment({ language, nativeRefresh }), tab = await f.add();
  assert.equal(await f.context.saveEditOnce(), true);
  assert.equal(tab.isDirty, false); assert.equal(tab.original, '# source\r\nnew\r\n');
  assert.equal(f.checkpoints.length, 1); assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.equal(f.saves().length, 1); assert.equal(f.queries().length, 0); assert.equal(f.refreshes().length, 1);
  assert.equal(f.counts.get(tab.path), 1);
  assert.match(f.toasts.at(-1)[0], language === 'en' ? /original was saved.*Select the original file again/ : /原件已保存.*重新选择原文件/);
  assert.doesNotMatch(JSON.stringify(f.toasts), /DO-NOT-DISPLAY|\{error\}|toast.saveFailed|保存失败|Save failed/);
});

test('a complete status discovered after an unknown save takes and releases its own refresh pin', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)),
    status: (body, { operations }) => response(operations.get(body.operation_id) || pending(body.operation_id)) });
  const tab = await f.add(); assert.equal(await f.context.saveEditOnce(), false);
  const request = f.saves()[0].body; f.operations.set(request.provider_operation_id, f.receipt(request));
  const before = f.accessCalls.length;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab), true);
  assert.deepEqual(f.accessCalls.slice(before).map(call => call.action), ['retain', 'refresh_after_save', 'release']);
  assert.equal(f.refreshes()[0].document_id, request.review_session.document_id);
  assert.equal(f.refreshes()[0].operation_id, request.provider_operation_id);
  assert.equal(f.counts.get(tab.path), 1); assert.equal(tab.isDirty, false); assert.equal(f.saves().length, 1);
});

test('a completed reconciliation refreshes while its reconciliation scope remains pinned', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)), status(body, { calls, receipt }) {
    return body.action === 'provider_save_reconcile' ? response(receipt(calls.find(call => call.route === '/api/save').body)) : response(pending(body.operation_id));
  } });
  const tab = await f.add(); assert.equal(await f.context.saveEditOnce(), false);
  const before = f.accessCalls.length;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), true);
  assert.deepEqual(f.accessCalls.slice(before).map(call => call.action), ['retain', 'refresh_after_save', 'release']);
  assert.equal(f.counts.get(tab.path), 1); assert.equal(tab.isDirty, false); assert.equal(f.refreshes().length, 1);
});

test('failure to reacquire a refresh pin cannot erase a genuine completed status', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)),
    status: (body, { operations }) => response(operations.get(body.operation_id) || pending(body.operation_id)) });
  const tab = await f.add(); assert.equal(await f.context.saveEditOnce(), false);
  const request = f.saves()[0].body; f.operations.set(request.provider_operation_id, f.receipt(request)); f.failScope(true);
  assert.equal(await f.context.ReadMDProviderSave.resume(tab), true);
  assert.equal(f.refreshes().length, 0); assert.equal(f.counts.get(tab.path), 1);
  assert.equal(tab.isDirty, false); assert.equal(tab.original, request.content); assert.equal(f.checkpoints.length, 1);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.match(f.toasts.at(-1)[0], /原件已保存.*重新选择原文件/);
});

test('delayed native bookmark refresh cannot bind a completed save to another active document', async () => {
  const wait = deferred(), f = environment({ async nativeRefresh() { await wait.promise; return { refreshed: true }; } });
  const a = await f.add('a'), saving = f.context.saveEditOnce();
  while (!f.refreshes().length) await tick();
  assert.equal(f.checkpoints.length, 0); assert.equal(f.counts.get(a.path), 2);
  const b = await f.add('b', { original: 'B original', content: 'B unsaved' });
  wait.resolve(); assert.equal(await saving, true);
  assert.equal(a.original, '# source\r\nnew\r\n'); assert.equal(a.isDirty, false);
  assert.equal(b.original, 'B original'); assert.equal(b.content, 'B unsaved'); assert.equal(b.isDirty, true);
  assert.equal(f.state.file, '/b.md'); assert.equal(f.area.value, 'B unsaved');
  assert.equal(f.refreshes().length, 1); assert.equal(f.refreshes()[0].path, '/a.md'); assert.equal(f.counts.get(a.path), 1);
});

test('retargeting a tab during delayed bookmark refresh cannot acknowledge the later document', async () => {
  const wait = deferred(), f = environment({ async nativeRefresh() { await wait.promise; return { refreshed: true }; } });
  const tab = await f.add(), saving = f.context.saveEditOnce();
  while (!f.refreshes().length) await tick();
  tab.path = '/later-document.md'; tab.original = 'later original'; tab.content = 'later unsaved'; f.area.value = tab.content;
  wait.resolve(); assert.equal(await saving, false);
  assert.equal(tab.path, '/later-document.md'); assert.equal(tab.original, 'later original');
  assert.equal(tab.content, 'later unsaved'); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  assert.equal(f.refreshes()[0].path, '/a.md'); assert.equal(f.counts.get('/a.md'), 1);
});

test('a delayed failed refresh keeps newer typing dirty while acknowledging only the completed body', async () => {
  const wait = deferred(), f = environment({ async nativeRefresh() { await wait.promise; return { refreshed: false, reselect_required: true }; } });
  const tab = await f.add(), saving = f.context.saveEditOnce(), saved = tab.content;
  while (!f.refreshes().length) await tick();
  const latest = saved + 'typed while bookmark refresh was pending\r\n'; tab.content = latest; f.area.value = lf(latest);
  wait.resolve(); assert.equal(await saving, true);
  assert.equal(tab.original, saved); assert.equal(tab.content, latest); assert.equal(tab.isDirty, true);
  assert.equal(f.area.value, lf(latest)); assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.equal(f.checkpoints.length, 1); assert.equal(f.counts.get(tab.path), 1);
  assert.match(f.toasts.at(-1)[0], /原件已保存.*重新选择原文件/);
});

test('a second save cannot query not-found while the original POST is still in flight', async () => {
  const wait = deferred(), f = environment({ async save(body, { receipt }) { await wait.promise; return response(receipt(body)); } });
  const tab = await f.add(), saving = f.context.saveEditOnce();
  while (!f.saves().length) await tick();
  assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.queries().length, 0); assert.equal(f.saves().length, 1);
  wait.resolve(); assert.equal(await saving, true); assert.equal(tab.isDirty, false);
});

test('not-found after a transport failure keeps the ID reserved because the original POST can still prepare later', async () => {
  const f = environment({ save() { throw new Error('connection lost before server preparation'); },
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add(); await f.context.saveEditOnce();
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.saves().length, 1); assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation);
  assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  assert(f.queries().every(call => call.body.operation_id === operation));
});

test('unknown publication retains original, draft, review and later typing through explicit read-only retries', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)) }), tab = await f.add();
  const changes = JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes);
  assert.equal(await f.context.saveEditOnce(), false);
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  f.area.value += 'later typing\n'; tab.content = '# source\r\nnew\r\nlater typing\r\n';
  assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.saves().length, 1); assert.equal(f.checkpoints.length, 0);
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(tab.isDirty, true);
  assert.equal(f.area.value, '# source\nnew\nlater typing\n');
  assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes), changes);
  assert(f.queries().every(call => call.body.operation_id === operation));
  assert(f.queries().some(call => call.body.action === 'provider_save_reconcile'));
  assert.equal(f.counts.get(tab.path), 1);
  assert.equal(f.calls.filter(call => call.body?.action === 'edit' || call.body?.action === 'resolve').length, 0);
  assert.match(f.toasts.at(-1)[0], /点按核验/);
  assert.equal(await f.context.ReadMDReview.flush(tab), false);
  assert.equal(await f.context.ReadMDReview.capture(tab), null);
  await assert.rejects(f.context.ReadMDReview.resolve(['plain:a'], 'accept', tab));
  assert.equal(f.context.ReadMDReview.busy(tab), true);
  assert.equal(f.calls.filter(call => call.body?.action === 'edit' || call.body?.action === 'resolve').length, 0);
  assert.equal(f.refreshes().length, 0, 'unknown observations cannot request a bookmark refresh');
});

test('the retained-state banner performs a real read-only check and clears its label on another tab', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)) });
  const a = await f.add('a'); await f.context.saveEditOnce();
  const button = f.nodes.get('review-persistence-status');
  assert.equal(button.hidden, false); assert.equal(button.disabled, false); assert.match(button.textContent, /点按核验/);
  const before = f.queries().length; button.events.get('click')();
  while (f.queries().length < before + 2) await tick();
  while (button.disabled) await tick();
  assert.equal(f.queries().at(-1).body.action, 'provider_save_reconcile'); assert.equal(f.saves().length, 1);
  const b = await f.add('b');
  assert.equal(button.hidden, true); assert.doesNotMatch(f.nodes.get('status-review').textContent, /待核验/);
  assert.equal(f.context.ReadMDReview.providerSave(b), null); assert(f.context.ReadMDReview.providerSave(a));
  const reader = { id: 'reader', path: '/reader.md', original: 'reader', content: 'reader', encoding: 'utf-8' };
  f.state.tabs.push(reader); f.activate(reader); f.context.document.dispatchEvent({ type: 'readmd:document-loaded' });
  assert.equal(button.hidden, true); assert.equal(f.nodes.get('status-review').hidden, true);
});

for (const invalid of ['legacy', 'operation', 'document', 'content', 'encoding', 'unverified']) test(`a ${invalid} success-looking response cannot clear dirty state`, async () => {
  const f = environment({ save(body, { receipt }) {
    const value = receipt(body);
    if (invalid === 'legacy') { delete value.provider_save; delete value.saved; }
    if (invalid === 'operation') value.provider_save.operation_id = 'different';
    if (invalid === 'document') value.document_id = 'different';
    if (invalid === 'content') value.saved_content += 'unbound';
    if (invalid === 'encoding') value.encoding = 'utf-16le';
    if (invalid === 'unverified') value.provider_save.verified = false;
    return response(value);
  } }), tab = await f.add();
  assert.equal(await f.context.saveEditOnce(), false); assert.equal(tab.isDirty, true);
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(f.checkpoints.length, 0);
  assert.equal(f.saves().length, 1); assert.equal(f.counts.get(tab.path), 1);
  assert.equal(f.refreshes().length, 0, 'a success-looking response is insufficient to request a native refresh');
});

test('failed scope acquisition or draft retention prevents every original write', async () => {
  for (const failure of ['scope', 'draft']) {
    const f = environment(), tab = await f.add();
    if (failure === 'scope') f.failScope(true); else f.allowFlush(false);
    assert.equal(await f.context.saveEditOnce(), false); assert.equal(f.saves().length, 0);
    assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(tab.isDirty, true);
    assert.equal(f.counts.get(tab.path), 1);
  }
});

test('canceling the mobile format choice preserves the original, pending review and draft without opening a picker', async () => {
  const f = environment({ copyChoice: 'cancel' }), tab = await f.add();
  const before = structuredClone({ original: tab.original, content: tab.content, path: tab.path, dirty: tab.isDirty,
    review: f.context.ReadMDReview.snapshot(tab) });
  const accessCount = f.accessCalls.length, requestCount = f.calls.length;
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copyChoices.length, 1);
  assert.deepEqual(f.copyChoices[0].choices.map(choice => choice.id), ['markdown', 'zip', 'cancel']);
  assert.equal(f.copied(), 0); assert.equal(f.saves().length, 0); assert.equal(f.downloads(), 0);
  assert.equal(f.calls.length, requestCount, 'canceling the choice does not encode or persist a different copy');
  assert.equal(f.accessCalls.length, accessCount, 'canceling the choice acquires no original scope');
  assert.deepEqual(structuredClone({ original: tab.original, content: tab.content, path: tab.path, dirty: tab.isDirty,
    review: f.context.ReadMDReview.snapshot(tab) }), before);
});

test('native Save As exports a retained unknown draft without retargeting or claiming original save', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)) }), tab = await f.add();
  await f.context.saveEditOnce(); const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), true);
  assert.equal(f.copied(), 1); assert.equal(tab.path, '/a.md'); assert.equal(tab.isDirty, true);
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(f.checkpoints.length, 0);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation);
  assert.equal(f.refreshes().length, 0, 'a native copy receipt cannot refresh the original bookmark');
});

for (const ios of [true, false]) test(`${ios ? 'iOS' : 'Android'} native Save As preserves pending review and the complete draft while exporting exact source`, async () => {
  const f = environment({ ios }), tab = await f.add();
  tab._recoveryContent = tab.content;
  const review = JSON.stringify(f.context.ReadMDReview.snapshot(tab));
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot(), { retarget: true }), true);
  assert.equal(f.copied(), 1); assert.equal(f.downloads(), 0); assert.equal(f.saves().length, 0);
  assert.equal(await f.copies[0].blob.text(), '# source\r\nnew\r\n'); assert.equal(f.copies[0].name, 'a.md');
  assert.equal(tab.path, '/a.md'); assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(tab.isDirty, true);
  assert.equal(tab._recoveryContent, '# source\r\nnew\r\n'); assert.equal(f.checkpoints.length, 0);
  assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab)), review);
  assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(f.calls.filter(call => call.body?.action === 'resolve').length, 0);
});

for (const outcome of [null, { canceled: true }, { saved: true }, { exportedCopy: true }, { saved: true, exportedCopy: false }]) test(`native copy cancellation or incomplete receipt ${JSON.stringify(outcome)} retains draft without acquiring original review authorization`, async () => {
  const f = environment({ nativeSave: () => outcome }), tab = await f.add();
  const review = JSON.stringify(f.context.ReadMDReview.snapshot(tab));
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 1); assert.equal(f.downloads(), 0); assert.equal(f.checkpoints.length, 0);
  assert.equal(tab.path, '/a.md'); assert.equal(tab.isDirty, true); assert.equal(tab.content, '# source\r\nnew\r\n');
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab)), review);
  assert(!f.toasts.some(([text]) => text.includes('toast.exportSuccess')));
});

test('a rejected native copy preserves the draft without acquiring an original review reservation', async () => {
  const f = environment({ nativeSave() { throw new Error('native copy unavailable'); } }), tab = await f.add();
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 1); assert.equal(f.downloads(), 0); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
});

for (const failure of ['false', 'throw']) test(`failed private snapshot retention (${failure}) prevents native copy`, async () => {
  const f = environment(), tab = await f.add();
  if (failure === 'false') f.allowFlush(false);
  else f.context.ReadMDRecovery.preserveNativeCopy = async () => { throw new Error('draft persistence failed'); };
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 0); assert.equal(f.downloads(), 0); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
});

for (const ios of [true, false]) test(`${ios ? 'iOS' : 'Android'} mobile Save As without an export bridge refuses a browser download`, async () => {
  const f = environment({ ios, native: false }), tab = await f.add();
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 0); assert.equal(f.downloads(), 0); assert.equal(f.saves().length, 0);
  assert.equal(tab.path, '/a.md'); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  assert.equal(f.context.ReadMDReview.busy(tab), false);
});

test('staged resources block native copy without pretending the resources were exported', async () => {
  const f = environment(), tab = await f.add(); tab.webAssets = [{ path: '/staged/image.png', reference: 'image.png' }];
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 0); assert.equal(f.downloads(), 0); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(tab.isDirty, true); assert.equal(tab.webAssets.length, 1); assert.equal(f.checkpoints.length, 0);
  assert(f.toasts.some(([text]) => text.includes('warn.asset_copy_failed')));
});

test('copying a frozen snapshot does not replace input made after its capture', async () => {
  const f = environment(), tab = await f.add(), snapshot = f.context.documentSaveSnapshot();
  f.area.value += 'newer live input\n'; tab.content += 'newer live input\r\n';
  assert.equal(await f.context.saveAsSnapshot(snapshot), true);
  assert.equal(await f.copies[0].blob.text(), snapshot.content); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(tab.content, '# source\r\nnew\r\nnewer live input\r\n'); assert.equal(f.checkpoints.length, 0);
});

test('native copy survives real review authorization rejection by retaining the visible body through production private recovery', async () => {
  const f = environment({ realRecovery: true, language: 'en', reviewEditError: 'review_not_authorized',
    save: () => response({ ok: false, error_code: 'document_operation_revision_changed' }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add(); assert.equal(await f.context.saveEditOnce(), false);
  const head = structuredClone(f.context.ReadMDReview.snapshot(tab));
  const latest = '# source\r\nnew\r\nINPUT AFTER EXTERNAL REPLACEMENT\r\n';
  f.area.value = lf(latest); tab.content = latest; tab.isDirty = true;
  assert.equal(await f.context.ReadMDReview.flush(tab), false, 'production edit FIFO is blocked by the original inode grant');
  const before = f.calls.length, original = tab.original, revision = tab.revision;
  assert.equal(await f.context.saveAs(), true, 'the production Save As entry point reaches the native picker despite the rejected review edit');
  assert.equal(f.copied(), 1); assert.equal(await f.copies[0].blob.text(), latest);
  const exportCalls = copyPersistenceCalls(f.calls.slice(before));
  assert(exportCalls.length === 2 && exportCalls.every(call => call.route === '/api/documents/history' && call.body.op === 'record'));
  const checkpoint = [...f.history.values()].find(row => row.entry.kind === 'checkpoint' && row.entry.reason === 'native_export_copy');
  const draft = [...f.history.values()].find(row => row.entry.kind === 'draft');
  assert.equal(checkpoint.content, latest); assert.equal(draft.content, latest); assert.equal(tab._recoveryContent, latest);
  assert.deepEqual(checkpoint.entry.context.review, { document_id: head.document_id, generation: head.generation, review_revision: head.review_revision, revision: head.revision });
  assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab)), JSON.stringify(head));
  assert.equal(f.context.ReadMDReview.busy(tab), true, 'the rejected original edit and its payload are not discarded');
  assert.equal(tab.original, original); assert.equal(tab.revision, revision); assert.equal(tab.path, '/a.md'); assert.equal(tab.isDirty, true);
  assert.equal(f.saves().length, 1); assert(!exportCalls.some(call => call.body.op === 'clear_draft'));
});

for (const outcome of ['cancel', 'failure', 'invalid']) test(`private recovery retains exact new input when native copy ends with ${outcome}`, async () => {
  const f = environment({ realRecovery: true, reviewEditError: 'review_not_authorized', nativeSave() {
    if (outcome === 'failure') throw new Error('native picker failed');
    return outcome === 'cancel' ? { canceled: true } : { saved: true };
  } }), tab = await f.add();
  const latest = tab.content + 'new input not in review\r\n'; f.area.value = lf(latest); tab.content = latest;
  assert.equal(await f.context.ReadMDReview.flush(tab), false);
  const before = f.calls.length;
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 1); assert.equal(tab.isDirty, true); assert.equal(tab._recoveryContent, latest);
  assert([...f.history.values()].some(row => row.entry.kind === 'checkpoint' && row.content === latest));
  assert([...f.history.values()].some(row => row.entry.kind === 'draft' && row.content === latest));
  assert(copyPersistenceCalls(f.calls.slice(before)).every(call => call.route === '/api/documents/history' && call.body.op === 'record'));
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(f.context.ReadMDReview.busy(tab), true);
});

for (const kind of ['checkpoint', 'draft']) test(`a production private ${kind} persistence failure prevents opening the native picker`, async () => {
  const f = environment({ realRecovery: true, historyRecord(body) { if (body.kind === kind) throw new Error('private persistence unavailable'); } }), tab = await f.add();
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 0); assert.equal(tab.isDirty, true); assert.equal(tab.original, '# source\r\nold\r\n');
  assert.equal(f.calls.filter(call => call.route === '/api/review' && call.body.action === 'edit').length, 0);
  if (kind === 'draft') assert([...f.history.values()].some(row => row.entry.kind === 'checkpoint' && row.content === tab.content));
});

test('a delayed private checkpoint keeps the clicked body separate from newer edits and another active document', async () => {
  const wait = deferred();
  const f = environment({ realRecovery: true, async historyRecord(body) { if (body.kind === 'checkpoint') await wait.promise; } });
  const a = await f.add('a'), snapshot = f.context.documentSaveSnapshot(), frozen = snapshot.content;
  const exporting = f.context.saveAsSnapshot(snapshot);
  while (!f.calls.some(call => call.body?.reason === 'native_export_copy')) await tick();
  const latest = frozen + 'A later input\r\n'; f.area.value = lf(latest); a.content = latest;
  const b = await f.add('b', { original: 'B original', content: 'B unsaved' });
  wait.resolve(); assert.equal(await exporting, true);
  assert.equal(await f.copies[0].blob.text(), frozen);
  const rows = [...f.history.values()];
  assert(rows.some(row => row.entry.kind === 'checkpoint' && row.entry.doc_key === snapshot.recoveryKey && row.content === frozen));
  assert(rows.some(row => row.entry.kind === 'draft' && row.entry.doc_key === snapshot.recoveryKey && row.content === latest));
  assert.equal(a._recoveryContent, latest); assert.equal(a.content, latest); assert.equal(b.content, 'B unsaved'); assert.equal(b.original, 'B original');
  assert.equal(f.state.activeTabId, b.id); assert.equal(f.area.value, 'B unsaved'); assert.equal(b._recoveryContent, undefined);
});

test('typing while the system picker is open retains the newer draft without changing the frozen export bytes', async () => {
  const wait = deferred(), f = environment({ realRecovery: true, nativeSave: async () => { await wait.promise; return { saved: true, exportedCopy: true }; } });
  const tab = await f.add(), snapshot = f.context.documentSaveSnapshot(), exporting = f.context.saveAsSnapshot(snapshot);
  while (!f.copied()) await tick();
  const latest = snapshot.content + 'typed during picker\r\n'; f.area.value = lf(latest); tab.content = latest;
  assert.equal(await f.context.ReadMDRecovery.flush(), true);
  wait.resolve(); assert.equal(await exporting, true);
  assert.equal(await f.copies[0].blob.text(), snapshot.content); assert.equal(tab.content, latest); assert.equal(tab._recoveryContent, latest);
  assert([...f.history.values()].some(row => row.entry.kind === 'draft' && row.content === latest));
  assert([...f.history.values()].some(row => row.entry.kind === 'checkpoint' && row.content === snapshot.content));
  assert.equal(tab.isDirty, true); assert(!f.calls.some(call => call.body?.op === 'clear_draft'));
});

test('closing the source during private retention cannot bind its frozen draft to the next document', async () => {
  const wait = deferred(), f = environment({ realRecovery: true, async historyRecord(body) { if (body.kind === 'checkpoint') await wait.promise; } });
  const a = await f.add('a'), snapshot = f.context.documentSaveSnapshot(), exporting = f.context.saveAsSnapshot(snapshot);
  while (!f.calls.some(call => call.body?.reason === 'native_export_copy')) await tick();
  f.state.tabs.splice(f.state.tabs.indexOf(a), 1);
  const b = await f.add('b', { original: 'B original', content: 'B unsaved' });
  wait.resolve(); assert.equal(await exporting, true);
  assert.equal(f.history.size, 1); const retained = [...f.history.values()][0];
  assert.equal(retained.entry.doc_key, snapshot.recoveryKey); assert.equal(retained.content, snapshot.content);
  assert.equal(retained.entry.path, '/a.md'); assert.equal(b._recoveryContent, undefined); assert.equal(b.path, '/b.md');
  assert(!f.state.tabs.includes(a)); assert.equal(f.state.activeTabId, b.id);
});

test('retargeting the source during private retention keeps the checkpoint attached to its captured identity', async () => {
  const wait = deferred(), f = environment({ realRecovery: true, async historyRecord(body) { if (body.kind === 'checkpoint') await wait.promise; } });
  const tab = await f.add(), snapshot = f.context.documentSaveSnapshot(), exporting = f.context.saveAsSnapshot(snapshot);
  while (!f.calls.some(call => call.body?.reason === 'native_export_copy')) await tick();
  tab.path = '/retargeted.md'; tab.recoveryKey = 'file:retargeted'; tab.content = 'new document body';
  f.area.value = tab.content; f.state.file = tab.path;
  wait.resolve(); assert.equal(await exporting, true);
  assert.equal(await f.copies[0].blob.text(), snapshot.content);
  assert.equal(f.history.size, 1); const retained = [...f.history.values()][0];
  assert.equal(retained.entry.doc_key, snapshot.recoveryKey); assert.equal(retained.entry.path, snapshot.path);
  assert.equal(retained.content, snapshot.content); assert.equal(tab._recoveryContent, undefined);
  assert.equal(tab.path, '/retargeted.md'); assert.equal(tab.content, 'new document body'); assert.equal(tab.isDirty, true);
});

test('reinitializing production recovery reloads the retained copy draft and acknowledged watermark without original-file access', async () => {
  const f = environment({ realRecovery: true, reviewEditError: 'review_not_authorized' }), tab = await f.add();
  const head = structuredClone(f.context.ReadMDReview.snapshot(tab));
  const latest = tab.content + 'not authorized for original review\r\n'; tab.content = latest; f.area.value = lf(latest);
  assert.equal(await f.context.ReadMDReview.flush(tab), false);
  assert.equal(await f.context.saveAs(), true);
  const key = tab.recoveryKey, before = f.calls.length;
  f.state.tabs = []; f.state.activeTabId = ''; f.state.file = ''; f.state.editing = false;
  vm.runInContext(recoverySource, f.context);
  const drafts = await f.context.ReadMDRecovery.sessionDrafts([key]), restored = drafts.get(key);
  assert.equal(restored.content, latest); assert.equal(restored.entry.doc_key, key);
  assert.deepEqual(restored.entry.context.review, { document_id: head.document_id, generation: head.generation, review_revision: head.review_revision, revision: head.revision });
  assert(f.calls.slice(before).every(call => call.route === '/api/documents/history'));
});

test('canceling or blocking export of an unknown original never removes its operation or review fence', async () => {
  for (const resources of [false, true]) {
    const f = environment({ save: body => response(pending(body.provider_operation_id)), nativeSave: () => ({ canceled: true }) });
    const tab = await f.add(); await f.context.saveEditOnce();
    const marker = f.context.ReadMDReview.providerSave(tab), before = f.queries().length;
    if (resources) tab.webAssets = [{ path: '/staged/image.png' }];
    assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
    assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, marker.operation_id);
    assert.equal(f.context.ReadMDReview.busy(tab), true); assert.equal(await f.context.ReadMDReview.flush(tab), false);
    assert.equal(f.queries().length, before); assert.equal(f.saves().length, 1); assert.equal(f.checkpoints.length, 0);
    assert.equal(f.copied(), resources ? 0 : 1); assert.equal(tab.isDirty, true);
  }
});

test('native copy during an in-flight original save does not release or replace that save reservation', async () => {
  const wait = deferred(), f = environment({ async save(body, { receipt }) { await wait.promise; return response(receipt(body)); } });
  const tab = await f.add(), saving = f.context.saveEditOnce();
  while (!f.saves().length) await tick();
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), true);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation);
  assert.equal(await f.context.saveEditOnce(), false); assert.equal(f.queries().length, 0);
  wait.resolve(); assert.equal(await saving, true); assert.equal(f.context.ReadMDReview.providerSave(tab), null);
});

test('exporting a native copy cannot satisfy an exit-after-save decision', async () => {
  const f = environment(), tab = await f.add();
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot(), { exitAfterSave: true }), false);
  assert.equal(f.copied(), 1); assert.equal(f.state.editing, true); assert.equal(tab.isDirty, true);
  assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(f.checkpoints.length, 0);
});

test('Office source still cannot enter the native Markdown copy path', async () => {
  const f = environment(), tab = await f.add(); tab.mode = 'office-preview';
  const before = f.calls.length;
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), false);
  assert.equal(f.copied(), 0); assert.equal(f.downloads(), 0); assert.equal(f.calls.length, before);
});

test('desktop browser Save As retains its existing download-only draft behavior', async () => {
  const f = environment({ ios: false, mobile: false, native: false }), tab = await f.add();
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), true);
  assert.equal(f.downloads(), 1); assert.equal(f.copied(), 0); assert.equal(f.checkpoints.length, 0);
  assert.equal(tab.path, '/a.md'); assert.equal(tab.isDirty, true); assert.equal(tab.original, '# source\r\nold\r\n');
  assert.equal(f.context.ReadMDReview.busy(tab), false);
});

test('desktop native Save As continues through its existing Python writer and retargets only its saved result', async () => {
  const f = environment({ ios: false, mobile: false }), tab = await f.add(), written = [];
  f.context.hasPy = true;
  f.context.py = { async save_as(content, name, assets, options) {
    written.push({ content, name, assets, options });
    return { ok: true, path: '/desktop-copy.md', mtime: 200, revision: 'desktop-saved', saved_content: content };
  } };
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot(), { retarget: true }), true);
  assert.equal(written.length, 1); assert.equal(written[0].content, '# source\r\nnew\r\n');
  assert.equal(written[0].options.review_session.document_id, 'review:a');
  assert.equal(f.copied(), 0); assert.equal(f.downloads(), 0); assert.equal(f.checkpoints.length, 1);
  assert.equal(tab.path, '/desktop-copy.md'); assert.equal(tab.isDirty, false);
});

test('a delayed final receipt updates its source tab after another document becomes active', async () => {
  const wait = deferred();
  const f = environment({ async save(body, { receipt }) { await wait.promise; return response(receipt(body)); } });
  const a = await f.add('a'), saving = f.context.saveEditOnce();
  while (!f.saves().length) await tick();
  const b = await f.add('b', { original: 'B original', content: 'B unsaved' });
  wait.resolve(); assert.equal(await saving, true);
  assert.equal(a.isDirty, false); assert.equal(b.isDirty, true); assert.equal(b.original, 'B original');
  assert.equal(f.state.file, '/b.md'); assert.equal(f.area.value, 'B unsaved');
  assert.equal(f.checkpoints[0].tab, a); assert.equal(f.counts.get(a.path), 1); assert.equal(f.counts.get(b.path), 1);
});

test('pending operations in two documents retain distinct IDs and retry only their own operation', async () => {
  const f = environment({ save: body => response(pending(body.provider_operation_id)) });
  const a = await f.add('a'); await f.context.saveEditOnce();
  const b = await f.add('b'); await f.context.saveEditOnce();
  const opA = f.context.ReadMDReview.providerSave(a), opB = f.context.ReadMDReview.providerSave(b);
  assert.notEqual(opA.operation_id, opB.operation_id);
  f.activate(a); const before = f.queries().length; await f.context.saveEditOnce();
  assert(f.queries().slice(before).every(call => call.body.operation_id === opA.operation_id && call.body.document_id === opA.document_id));
  assert.equal(f.context.ReadMDReview.providerSave(b).operation_id, opB.operation_id);
  assert.equal(f.saves().length, 2); assert.equal(a.isDirty, true); assert.equal(b.isDirty, true);
});

test('restart hydration retains the newer generic draft and resumes the durable operation ID', async () => {
  const operation_id = 'provider-recovered', intended = '# source\r\nnew\r\n';
  const f = environment({
    resume(body, { head, state, heads }) {
      const tab = state.tabs.find(tab => tab.path === body.path), snapshot = head(tab, intended);
      snapshot.provider_save = pending(operation_id).provider_save;
      heads.set(snapshot.document_id, snapshot); return { found: true, snapshot };
    },
    status(body, { heads }) {
      const snapshot = heads.get(body.document_id);
      return response({ ok: true, saved: true, document_id: body.document_id,
        provider_save: { operation_id, phase: 'complete', verified: true },
        saved_content: intended, revision: 'disk:recovered', encoding: 'utf-8', mtime: 200,
        review_edit_steps: [], review: { ...snapshot, provider_save: undefined, generation: 2, review_revision: 2 } });
    }
  });
  const latest = intended + 'newer unsaved input\r\n', tab = await f.add('a', { restore: true, content: intended, recovery: latest });
  assert.equal(f.area.value, lf(latest)); assert.equal(tab.isDirty, true);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation_id);
  assert.equal(await f.context.saveEditOnce(), true);
  assert.equal(f.saves().length, 0); assert(f.queries().every(call => call.body.operation_id === operation_id));
  assert.equal(tab.original, intended); assert.equal(tab.content, latest); assert.equal(tab.isDirty, true);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.deepEqual(f.refreshes(), [{ action: 'refresh_after_save', path: '/a.md', document_id: 'review:a', operation_id }]);
  assert.equal(f.counts.get(tab.path), 1);
});

test('seeing intended or original bytes never substitutes for a final publication receipt', async () => {
  for (const observation of ['intended_bytes_present', 'original_bytes_present', 'conflict', 'unavailable', 'missing']) {
    const f = environment({ save: body => response(pending(body.provider_operation_id)),
      status: body => response({ ...pending(body.operation_id), observation }) }), tab = await f.add();
    await f.context.saveEditOnce(); assert.equal(await f.context.saveEditOnce(), false);
    assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0); assert.equal(f.saves().length, 1);
    assert.equal(f.refreshes().length, 0);
  }
});

for (const error_code of ['encoding_unrepresentable', 'provider_save_atomic_replace_unavailable', 'provider_save_cross_volume_unsupported']) test(`not-found after explicit ${error_code} rejection ends the attempt without automatic rewrite or UTF-8 fallback`, async () => {
  const f = environment({ save: () => response({ ok: false, error_code, char: '字' }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add('a', { encoding: 'windows-1252' });
  await f.context.saveEditOnce(); const first = f.saves()[0].body.provider_operation_id;
  assert.equal(f.saves().length, 1); assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.equal(tab.isDirty, true); assert.equal(tab.encoding, 'windows-1252'); assert.equal(f.confirms(), 0);
  await f.context.saveEditOnce(); assert.equal(f.saves().length, 2);
  assert.notEqual(f.saves()[1].body.provider_operation_id, first);
});

for (const language of ['zh-CN', 'en', 'translated']) test(`cross-volume rejection has a readable ${language} message without server paths`, async () => {
  const privatePath = '/private/readmd-stage/DO-NOT-DISPLAY';
  const f = environment({ save: () => response({ ok: false, error_code: 'provider_save_cross_volume_unsupported', error: privatePath,
    provider_staging: { cleanup_pending: true, retained: true, path: privatePath } }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  f.context.i18n.currentLang = language;
  if (language === 'translated') f.context.i18n.t = key => key === 'error.provider_save_cross_volume_unsupported' ? 'Translated cross-volume refusal; draft retained.' : key;
  const tab = await f.add(); assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  assert.doesNotMatch(JSON.stringify(f.toasts), /DO-NOT-DISPLAY|readmd-stage|provider_staging|cleanup_pending/);
  assert.match(f.toasts.at(-1)[0], language === 'zh-CN' ? /其他存储卷.*已保留.*另存副本/ : language === 'en' ? /different storage volume.*retained.*copy/ : /Translated cross-volume refusal/);
});

test('cross-volume rejection remains reserved after a failed query until a later same-ID not-found confirms the explicit preflight refusal', async () => {
  let queries = 0;
  const f = environment({ save: () => response({ ok: false, error_code: 'provider_save_cross_volume_unsupported' }, false),
    status() { if (++queries === 1) throw new Error('query unavailable'); return response({ ok: false, error_code: 'provider_save_not_found' }, false); } });
  const tab = await f.add(); await f.context.saveEditOnce();
  const marker = f.context.ReadMDReview.providerSave(tab); assert(marker);
  assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(f.saves().length, 1);
  assert(f.queries().every(call => call.body.operation_id === marker.operation_id));
  assert.equal(tab.isDirty, true); assert.match(f.toasts.at(-1)[0], /其他存储卷/);
});

for (const language of ['zh-CN', 'en']) for (const error_code of ['document_operation_revision_changed', 'review_save_conflict']) test(`actual ${language} conflict translation is formatted and the rejected draft remains editable and exportable (${error_code})`, async () => {
  const f = environment({ language, save: () => response({ ok: false, error_code, error: '/private/DO-NOT-DISPLAY' }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add(), changes = JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes);
  assert.equal(await f.context.saveEditOnce(), false);
  const detail = f.context.i18n.dict['error.review_save_conflict'];
  assert.equal(f.toasts.at(-1)[0], f.context.i18n.t('toast.saveFailed', { error: detail }));
  assert.doesNotMatch(JSON.stringify(f.toasts), /\{error\}|DO-NOT-DISPLAY/);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  const latest = '# source\r\nnew editable draft\r\n'; f.area.value = lf(latest); tab.content = latest;
  assert.equal(await f.context.ReadMDReview.flush(tab), true);
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), true);
  assert.equal(await f.copies[0].blob.text(), latest); assert.equal(f.saves().length, 1);
  assert.equal(tab.path, '/a.md'); assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(tab.isDirty, true);
  assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes), changes);
});

for (const language of ['zh-CN', 'en']) test(`explicit resource preflight refusal releases only after same-ID not-found and has a useful ${language} message`, async () => {
  const f = environment({ language, save: () => response({ ok: false, error_code: 'provider_save_resources_unsupported', error: '/private/DO-NOT-DISPLAY' }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add('a', { original: '![original](local.png)\r\n', content: 'plain retained draft\r\n' });
  const changes = JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes);
  assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(f.saves().length, 1); assert.equal(f.queries()[0].body.operation_id, f.saves()[0].body.provider_operation_id);
  assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  assert.match(f.toasts.at(-1)[0], language === 'zh-CN' ? /资源.*已保留/ : /resources.*retained/);
  assert.doesNotMatch(JSON.stringify(f.toasts), /\{error\}|DO-NOT-DISPLAY|provider_save_resources_unsupported/);
  assert.equal(await f.context.saveAsSnapshot(f.context.documentSaveSnapshot()), true); assert.equal(f.copied(), 1);
  assert.equal(tab.original, '![original](local.png)\r\n'); assert.equal(JSON.stringify(f.context.ReadMDReview.snapshot(tab).changes), changes);
});

for (const error_code of ['review_save_conflict', 'provider_save_resources_unsupported']) for (const phase of ['prepared', 'publication_unknown']) test(`${error_code} with an observed ${phase} record never releases on a later not-found`, async () => {
  let queries = 0;
  const f = environment({ language: 'zh-CN', save: () => response({ ok: false, error_code }, false),
    status(body) { return response(++queries === 1 ? { ...pending(body.operation_id), provider_save: { ...pending(body.operation_id).provider_save, phase } } :
      { ok: false, error_code: 'provider_save_not_found' }, false); } });
  const tab = await f.add(); await f.context.saveEditOnce();
  const marker = f.context.ReadMDReview.providerSave(tab); assert(marker);
  assert.equal(await f.context.saveEditOnce(), false); assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, marker.operation_id);
  assert.equal(f.context.ReadMDReview.busy(tab), true); assert.equal(tab.isDirty, true);
  assert.equal(f.saves().length, 1); assert.equal(f.checkpoints.length, 0);
  assert(f.queries().every(call => call.body.operation_id === marker.operation_id));
});

test('an error-looking conflict with a provider marker is retained even when its first status query reports not-found', async () => {
  const f = environment({ save: body => response({ ...pending(body.provider_operation_id), error_code: 'review_save_conflict' }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add(); await f.context.saveEditOnce();
  assert(f.context.ReadMDReview.providerSave(tab)); assert.equal(f.context.ReadMDReview.busy(tab), true);
  assert.equal(f.saves().length, 1); assert.equal(tab.isDirty, true);
});

for (const copy of [false, true]) for (const failure of ['flush', 'native']) test(`actual translations never leak a placeholder during ${copy ? 'copy' : 'original'} ${failure} failure`, async () => {
  const f = environment({ language: 'zh-CN', nativeSave() { throw new Error('native operation unavailable'); } }), tab = await f.add();
  if (failure === 'flush') f.allowFlush(false);
  else if (!copy) f.failScope(true);
  assert.equal(await (copy ? f.context.saveAsSnapshot(f.context.documentSaveSnapshot()) : f.context.saveEditOnce()), false);
  assert.doesNotMatch(JSON.stringify(f.toasts), /\{(?:error|name)\}/);
  assert.match(f.toasts.at(-1)[0], /保存失败/); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
});

for (const error_code of ['provider_save_same_path_required', 'review_needs_recovery', 'rename_recovery_pending',
  'review_stale_generation', 'review_stale_revision', 'review_budget', 'cancelled', 'review_invalid_request',
  'review_not_found', 'review_save_in_progress', 'review_call_conflict']) test(`completed bare ${error_code} rejection can release only its same-ID absent attempt`, async () => {
  const f = environment({ save: () => response({ ok: false, error_code }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add(); assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(f.context.ReadMDReview.busy(tab), false);
  assert.equal(f.saves().length, 1); assert.equal(f.queries().length, 1);
  assert.equal(f.queries()[0].body.operation_id, f.saves()[0].body.provider_operation_id);
  assert.equal(tab.isDirty, true); assert.equal(tab.original, '# source\r\nold\r\n'); assert.equal(f.checkpoints.length, 0);
});

for (const error_code of ['review_persistence_failed', 'document_operation_storage', 'document_operation_lock', 'unrecognized_failure']) test(`${error_code} plus not-found cannot authorize release`, async () => {
  const f = environment({ save: () => response({ ok: false, error_code }, false),
    status: () => response({ ok: false, error_code: 'provider_save_not_found' }, false) });
  const tab = await f.add(); await f.context.saveEditOnce(); const marker = f.context.ReadMDReview.providerSave(tab);
  assert(marker); assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, marker.operation_id);
  assert.equal(f.saves().length, 1); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
});

test('explicit verification ends Prepared with an exact aborted receipt without saving or clearing newer input', async () => {
  const f = preparedEnvironment(), tab = await f.add();
  assert.equal(await f.context.saveEditOnce(), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab).phase, 'prepared');
  assert.equal(f.queries().filter(call => call.body.action === 'provider_save_abort_prepared').length, 0);
  const fileState = { original: tab.original, revision: tab.revision, mtime: tab.mtime, encoding: tab.encoding, path: tab.path, isDirty: tab.isDirty };
  const latest = '# source\r\nnew\r\nlater input\r\n'; f.area.value = lf(latest); tab.content = latest; tab._recoveryContent = latest;
  assert.equal(await f.context.ReadMDReview.flush(tab), false);
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.deepEqual({ original: tab.original, revision: tab.revision, mtime: tab.mtime, encoding: tab.encoding, path: tab.path, isDirty: tab.isDirty }, fileState);
  assert.equal(tab._recoveryContent, latest); assert.equal(f.checkpoints.length, 0); assert.equal(f.saves().length, 1);
  assert.equal(f.counts.get(tab.path), 1); assert.equal(f.queries().filter(call => call.body.action === 'provider_save_abort_prepared').length, 1);
  assert(f.queries().every(call => call.body.operation_id === operation));
  assert.equal(f.context.ReadMDReview.snapshot(tab).last_event_id, 2);
  assert.equal(f.context.ReadMDReview.snapshot(tab).recovery, null); assert.equal(await f.context.ReadMDReview.flush(tab), true);
  assert.equal(f.area.value, lf(latest)); assert.match(f.toasts.at(-1)[0], /尚未发布.*原件未写入.*已保留/);
  assert.equal(f.refreshes().length, 0, 'aborting an unpublished save cannot refresh a bookmark');
});

test('lost abort acknowledgement only queries the same tombstone and never repeats the write or abort', async () => {
  const f = preparedEnvironment({ abort(body, ctx) {
    const value = abortedReceipt(body.operation_id, body.document_id, ctx.heads.get(body.document_id));
    ctx.operations.set(body.operation_id, value); ctx.heads.set(body.document_id, value.review); throw new Error('lost abort response');
  } }), tab = await f.add(); await f.context.saveEditOnce();
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(f.saves().length, 1);
  assert.equal(f.queries().filter(call => call.body.action === 'provider_save_abort_prepared').length, 1);
  assert.equal(f.queries().at(-1).body.action, 'provider_save_status'); assert(f.queries().every(call => call.body.operation_id === operation));
  assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  const count = f.queries().length; await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }); assert.equal(f.queries().length, count);
});

test('publication winning the Prepared abort CAS retains unknown and subsequent verification only reconciles it', async () => {
  const f = preparedEnvironment({ abort(body, ctx) {
    const value = { ...pending(body.operation_id), document_id: body.document_id };
    ctx.operations.set(body.operation_id, value); return response(value, false);
  } }), tab = await f.add(); await f.context.saveEditOnce();
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab).phase, 'publication_unknown');
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.queries().filter(call => call.body.action === 'provider_save_abort_prepared').length, 1);
  assert.equal(f.queries().at(-1).body.action, 'provider_save_reconcile');
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation); assert.equal(f.saves().length, 1);
  assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0); assert.equal(f.counts.get(tab.path), 1);
});

test('a completed publication winning the abort race still requires and uses its real final save receipt', async () => {
  const f = preparedEnvironment({ abort(body, ctx) {
    const request = ctx.calls.find(call => call.route === '/api/save').body;
    const value = ctx.receipt(request); ctx.operations.set(body.operation_id, value); return response(value);
  } }), tab = await f.add(); await f.context.saveEditOnce();
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), true);
  assert.equal(tab.isDirty, false); assert.equal(f.checkpoints.length, 1); assert.equal(f.saves().length, 1);
});

for (const [name, mutate] of [
  ['saved flag', value => { value.saved = true; }], ['success flag', value => { value.ok = true; }],
  ['wrong operation', value => { value.provider_save.operation_id = 'other'; }], ['wrong document', value => { value.document_id = 'other'; }],
  ['verified flag', value => { value.provider_save.verified = true; }], ['retry flag', value => { value.provider_save.can_retry_write = true; }],
  ['review identity', value => { value.review.document_id = 'other'; }], ['generation', value => { value.review.generation++; }],
  ['review revision', value => { value.review.review_revision++; }], ['body', value => { value.review.content += 'changed'; }],
  ['disk revision', value => { value.review.disk_revision = 'different'; }], ['recovery', value => { value.review.recovery = { reason: 'conflict' }; }],
  ['review decision', value => { value.review.changes[0].decision = 'accepted'; }], ['event regression', value => { value.review.last_event_id = 0; }]
]) test(`an aborted response with ${name} mismatch keeps its reservation and full draft`, async () => {
  const f = preparedEnvironment({ abort(body, ctx) {
    const value = abortedReceipt(body.operation_id, body.document_id, ctx.heads.get(body.document_id)); mutate(value); return response(value);
  } }), tab = await f.add(); await f.context.saveEditOnce();
  const original = tab.original, revision = tab.revision, operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation);
  assert.equal(tab.original, original); assert.equal(tab.revision, revision); assert.equal(tab.isDirty, true);
  assert.equal(f.checkpoints.length, 0); assert.equal(f.saves().length, 1);
});

test('an unsuccessful abort and unavailable status remain reserved rather than inferring aborted', async () => {
  let queries = 0;
  const f = preparedEnvironment({ abort() { throw new Error('transport interrupted'); },
    query(body, ctx) { if (++queries > 2) throw new Error('status interrupted'); return response(ctx.operations.get(body.operation_id)); }
  }), tab = await f.add(); await f.context.saveEditOnce();
  const operation = f.context.ReadMDReview.providerSave(tab).operation_id;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab).operation_id, operation);
  assert.equal(tab.isDirty, true); assert.equal(f.saves().length, 1); assert.equal(f.checkpoints.length, 0);
});

test('restarted Prepared verification applies aborted metadata while retaining a newer recovery draft', async () => {
  const operation = 'provider-restart-abort', intended = '# source\r\nnew\r\n', latest = intended + 'recovered later input\r\n';
  const f = environment({ resume(body, { head, heads, state }) {
    const tab = state.tabs.find(tab => tab.path === body.path), snapshot = head(tab, intended);
    snapshot.provider_save = preparedStatus(operation, snapshot.document_id).provider_save;
    snapshot.recovery = { reason: 'provider_save_recovery_pending', operation_id: operation, phase: 'prepared' }; snapshot.status = 'needs_recovery';
    heads.set(snapshot.document_id, snapshot); return { found: true, snapshot };
  }, status(body, ctx) {
    if (body.action !== 'provider_save_abort_prepared') return response(preparedStatus(operation, body.document_id));
    const value = abortedReceipt(operation, body.document_id, ctx.heads.get(body.document_id));
    ctx.heads.set(body.document_id, value.review); return response(value);
  } });
  const tab = await f.add('a', { restore: true, content: intended, recovery: latest }), revision = tab.revision, original = tab.original;
  assert.equal(await f.context.ReadMDProviderSave.resume(tab, { reconcile: true }), false);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null); assert.equal(await f.context.ReadMDReview.flush(tab), true);
  assert.equal(f.area.value, lf(latest)); assert.equal(tab._recoveryContent, latest); assert.equal(tab.original, original); assert.equal(tab.revision, revision);
  assert.equal(tab.isDirty, true); assert.equal(f.saves().length, 0); assert.equal(f.checkpoints.length, 0);
});

test('a delayed abort response only unlocks its original document after another tab becomes active', async () => {
  const wait = deferred(), f = preparedEnvironment({ async abort(body, ctx) {
    await wait.promise; const value = abortedReceipt(body.operation_id, body.document_id, ctx.heads.get(body.document_id));
    ctx.heads.set(body.document_id, value.review); return response(value);
  } });
  const a = await f.add('a'); await f.context.saveEditOnce();
  const checking = f.context.ReadMDProviderSave.resume(a, { reconcile: true });
  while (!f.queries().some(call => call.body.action === 'provider_save_abort_prepared')) await tick();
  const b = await f.add('b', { original: 'B original', content: 'B unsaved' });
  wait.resolve(); assert.equal(await checking, false);
  assert.equal(f.context.ReadMDReview.providerSave(a), null); assert.equal(f.context.ReadMDReview.providerSave(b), null);
  assert.equal(a.isDirty, true); assert.equal(a.original, '# source\r\nold\r\n'); assert.equal(b.original, 'B original'); assert.equal(b.isDirty, true);
  assert.equal(f.state.file, '/b.md'); assert.equal(f.area.value, 'B unsaved'); assert.equal(f.checkpoints.length, 0);
});

for (const lost of [false, true]) test(`pending staging cleanup does not invalidate a verified ${lost ? 'queried' : 'direct'} final receipt`, async () => {
  const f = environment({ save(body, { receipt, operations }) {
    const value = { ...receipt(body), provider_staging: { cleanup_pending: true, retained: true, path: '/private/DO-NOT-DISPLAY' } };
    operations.set(body.provider_operation_id, value);
    if (lost) throw new Error('lost response');
    return response(value);
  } }), tab = await f.add();
  assert.equal(await f.context.saveEditOnce(), true); assert.equal(tab.isDirty, false); assert.equal(f.checkpoints.length, 1);
  assert.equal(f.saves().length, 1); assert.equal(f.queries().length, lost ? 1 : 0);
  assert.equal(f.context.ReadMDReview.providerSave(tab), null);
  assert.doesNotMatch(JSON.stringify(f.toasts), /DO-NOT-DISPLAY|provider_staging|cleanup_pending|toast.saveFailed/);
});

for (const shape of ['no_receipt', 'unknown', 'unverified']) test(`pending staging cleanup cannot turn ${shape} into a saved document`, async () => {
  const f = environment({ save(body, { receipt }) {
    const staging = { cleanup_pending: true, retained: true, path: '/private/DO-NOT-DISPLAY' };
    const value = shape === 'no_receipt' ? { ok: true, saved: true } : shape === 'unknown' ? pending(body.provider_operation_id) : receipt(body);
    if (shape === 'unverified') value.provider_save.verified = false;
    return response({ ...value, provider_staging: staging });
  } }), tab = await f.add();
  assert.equal(await f.context.saveEditOnce(), false); assert.equal(tab.isDirty, true); assert.equal(f.checkpoints.length, 0);
  assert(f.context.ReadMDReview.providerSave(tab)); assert.equal(f.saves().length, 1);
  assert.equal(tab.original, '# source\r\nold\r\n');
  assert.doesNotMatch(JSON.stringify(f.toasts), /DO-NOT-DISPLAY|provider_staging|cleanup_pending|storage.saved/);
});

for (const mobile of [false, true]) test(`${mobile ? 'Android private copy' : 'desktop'} keeps the existing non-provider save contract`, async () => {
  const f = environment({ ios: false, mobile, save: body => response({ ok: true, mtime: 200, revision: 'saved', saved_content: body.content }) });
  const tab = await f.add(); if (mobile) tab.browserCopy = true;
  assert.equal(await f.context.saveEditOnce(), true);
  assert.equal(f.saves()[0].body.provider_operation_id, undefined); assert.equal(f.queries().length, 0);
  assert.equal(tab.isDirty, false); assert.equal(f.checkpoints.length, 1);
  assert.equal(f.refreshes().length, 0);
});
