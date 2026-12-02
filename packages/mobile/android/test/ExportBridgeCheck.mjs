import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { createHash, webcrypto } from 'node:crypto';

const script = fs.readFileSync(new URL('../web/export-bridge.js', import.meta.url), 'utf8');
const preview = fs.readFileSync(new URL('../../../../assets/js/editor/preview.js', import.meta.url), 'utf8');
const providerSave = fs.readFileSync(new URL('../../../../assets/js/editor/provider-save.js', import.meta.url), 'utf8');
let checks = 0;
function check(value, message) { assert.ok(value, message); checks++; }
function loadSaveModules(context) {
  context.window.crypto ||= webcrypto;
  context.TextEncoder ||= TextEncoder;context.Uint8Array ||= Uint8Array;context.atob ||= atob;
  context.askChoice ||= async () => 'markdown';
  context.apiFetch ||= async (route, request) => {
    assert.equal(route, '/api/document/encode-copy');
    assert.equal(request.headers['Content-Type'], 'application/octet-stream');
    const bytes = Buffer.from(request.body), body = { content: bytes.toString('utf8'), encoding: request.headers['X-ReadMD-Copy-Encoding'],
      revision: request.headers['X-ReadMD-Copy-Revision'], line_ending: request.headers['X-ReadMD-Copy-Line-Ending'], format: request.headers['X-ReadMD-Copy-Format'] };
    assert.deepEqual(bytes, Buffer.from(body.content));
    assert.equal(body.encoding, 'utf-8');
    const sha256 = createHash('sha256').update(bytes).digest('hex');assert.equal(body.revision, sha256);
    return { ok: true, json: async () => ({ ok: true, format: body.format, revision: body.revision, encoding: body.encoding,
      line_ending: body.line_ending, mime: (body.format === 'text' ? 'text/plain' : 'text/markdown') + ';charset=utf-8',
      transfer_encoding: 'base64', bytes_base64: bytes.toString('base64'), size: bytes.length, sha256 }) };
  };
  // Match production loading: the platform adapter wraps the shared editor
  // actions after their full definitions, rather than testing an old fragment.
  vm.runInContext(preview, context, { filename: 'assets/js/editor/preview.js' });
  vm.runInContext(providerSave, context, { filename: 'assets/js/editor/provider-save.js' });
  check(typeof context.window.ReadMDProviderSave?.install === 'function', 'production provider-save adapter is loaded');
}

function harness(options = {}) {
  const handlers = new Map(), calls = [], chunks = [];
  const window = {
    addEventListener(type, callback) { handlers.set(type, callback); },
    removeEventListener(type, callback) { if (handlers.get(type) === callback) handlers.delete(type); },
  };
  window.top = options.iframe ? {} : window;
  const port = {
    start() {}, close() { this.closed = true; },
    postMessage(raw) {
      const value = JSON.parse(raw); calls.push(value);
      check(raw.length < 45 * 1024, 'bounded IPC envelope');
      let result = { accepted: true }, error;
      if (value.action === 'origin') {
        result = { copy: options.copy ?? false };
        if (options.originFailure) error = '来源未确认';
      }
      if (value.action === 'begin') result = { transfer: 'private-transfer' };
      if (value.action === 'chunk') chunks.push(Buffer.from(value.data, 'base64'));
      if (value.action === 'save') {
        if (options.fail) error = '回读未确认';
        else result = options.cancel ? { canceled: true } : { saved: true, exportedCopy: true };
      }
      queueMicrotask(() => {
        // Incorrect capability replies cannot resolve the request.
        this.onmessage({ data: JSON.stringify({ nonce: 'wrong', request: value.request, result: { wrong: true } }) });
        this.onmessage({ data: JSON.stringify({ nonce: 'capability', request: value.request, result, error }) });
      });
    },
  };
  const context = vm.createContext({ window, Blob, Uint8Array, btoa, setTimeout, clearTimeout });
  vm.runInContext(script + '("capability");', context);
  if (!options.iframe) {
    handlers.get('message')({ data: 'readmd-export:wrong', ports: [port] });
    check(port.onmessage === undefined, 'wrong capability cannot attach native port');
    handlers.get('message')({ data: 'readmd-export:capability', ports: [port] });
  }
  return { window, port, calls, chunks, close() { handlers.get('pagehide')?.(); } };
}

{
  const page = harness();
  try {
    const content = '# 中文\r\n' + ' 📝\n'.repeat(15000);
    const blob = new Blob([content], { type: 'text/markdown;charset=utf-8' });
    const result = await page.window.ReadMDNativeSaveDocument(blob, '中文笔记.md');
    check(result.saved === true && result.exportedCopy === true, 'save waits for native verified-copy acknowledgement');
    assert.deepEqual(Buffer.concat(page.chunks), Buffer.from(content)); checks++;
    check(page.chunks.every(chunk => chunk.length <= 32768), 'all chunks respect the byte cap');
    check(page.calls[0].size === blob.size, 'declared size counts UTF-8 bytes');
    check(page.calls.at(-1).action === 'save', 'picker requested after complete snapshot upload');
    await assert.rejects(page.window.ReadMDNativeSaveDocument(new Blob([new Uint8Array(32 * 1024 * 1024 + 1)]), 'large.md'), /32 MiB/); checks++;
    await assert.rejects(page.window.ReadMDNativeSaveDocument('text', 'wrong.md'), /数据无效/); checks++;
  } finally { page.close(); }
  check(page.port.closed, 'page exit closes IPC port');
}
for (const options of [{ cancel: true }, { fail: true }]) {
  const page = harness(options);
  try {
    if (options.cancel) {
      const result = await page.window.ReadMDNativeSaveDocument(new Blob([]), 'empty.md');
      check(result.canceled === true, 'native picker cancellation propagates');
      check(!page.calls.some(call => call.action === 'chunk'), 'empty document sends no chunks');
    } else {
      await assert.rejects(page.window.ReadMDNativeSaveDocument(new Blob(['draft']), 'draft.md'), /回读未确认/); checks++;
      check(page.calls.at(-1).action === 'cancel', 'failed save cleans up active native transfer');
    }
  } finally { page.close(); }
}
{
  const iframe = harness({ iframe: true });
  check(iframe.window.ReadMDNativeSaveDocument === undefined, 'bridge is never installed in an iframe');
  check(iframe.window.ReadMDNativeDocumentOrigin === undefined, 'origin bridge is never installed in an iframe');
}
for (const copy of [true, false, 'true']) {
  const page = harness({ copy });
  try {
    check(await page.window.ReadMDNativeDocumentOrigin('/synthetic/exact.md') === (copy === true), 'only boolean true confirms native import origin');
    check(page.calls.length === 1 && page.calls[0].action === 'origin' && page.calls[0].path === '/synthetic/exact.md', 'query transmits exact path only on trusted port');
    check(!page.calls.some(call => ['begin', 'chunk', 'save'].includes(call.action)), 'origin lookup does not create a save or registration request');
    check(await page.window.ReadMDNativeDocumentOrigin('bad\0path') === false && page.calls.length === 1, 'invalid origin paths fail without IPC');
  } finally { page.close(); }
}
{
  const page = harness({ originFailure: true });
  try { await assert.rejects(page.window.ReadMDNativeDocumentOrigin('/synthetic.md'), /来源未确认/); checks++; }
  finally { page.close(); }
}
for (const outcome of ['saved', 'cancel', 'failure', 'invalid']) {
  for (const exitAfterSave of [false, true]) {
    const tab = { mode: 'file', path: '/private/draft.md', isDirty: true, content: 'new draft', review: 'pending' };
    const before = structuredClone(tab); const toasts = [];
    let retentions = 0, prepares = 0, finishes = 0;
    const context = vm.createContext({ Blob, hasPy: false, navigator: { language: 'zh-CN' }, showToast: text => toasts.push(text),
      window: { READMD_MOBILE: true, i18n: { t: key => key }, ReadMDRecovery: { preserveNativeCopy: async (snapshot, review) => {
        retentions++; check(snapshot.content === tab.content && review.document_id === 'review-token', 'exact body and acknowledged review watermark are retained before picker'); return true;
      } },
        ReadMDReview: { providerSave: () => null, snapshot: () => ({ document_id: 'review-token', generation: 1, review_revision: 2, revision: 'review-revision' }),
          prepareSave: async () => { prepares++; throw Error('original authorization unavailable'); }, finishSave: () => { finishes++; } },
        ReadMDNativeSaveDocument: async (blob, name) => {
          check(blob instanceof Blob && name === 'draft.md', 'shared Save As passes blob and basename');
          if (outcome === 'failure') throw Error('provider failed');
          return outcome === 'saved' ? { saved: true, exportedCopy: true } : outcome === 'cancel' ? { canceled: true } : { saved: true };
        } },
    });
    context.ReadMDReview = context.window.ReadMDReview;
    loadSaveModules(context);
    context.snapshot = { tab, content: tab.content, name: 'draft.md' }; context.options = { exitAfterSave };
    const saved = await vm.runInContext('saveAsSnapshot(snapshot, options)', context);
    check(saved === (outcome === 'saved' && !exitAfterSave), 'failure/cancel never permits closing the current draft');
    assert.deepEqual(tab, before); checks++;
    check(retentions === 1 && prepares === 0 && finishes === 0, 'copy retention needs no original-review authorization or foreign reservation release');
    check(outcome !== 'saved' || toasts.some(text => text.includes('toast.exportSuccess') && text.includes('storage.draftKept')), 'success uses translated export and retained-draft keys');
  }
}
{
  const tab = { mode: 'file', isDirty: true, content: '![image](staged.png)', webAssets: [{ path: '/private/staged.png', reference: 'staged.png' }] };
  const before = structuredClone(tab), toasts = []; let calls = 0, finishes = 0;
  const context = vm.createContext({ Blob, hasPy: false, showToast: text => toasts.push(text),
    window: { READMD_MOBILE: true, i18n: { t: key => key }, ReadMDRecovery: { flush: async () => true },
      ReadMDReview: { finishSave: () => { finishes++; } },
      ReadMDNativeSaveDocument: async () => { calls++; return { saved: true, exportedCopy: true }; } },
    snapshot: { tab, content: tab.content, name: 'with-resource.md', reviewPrepared: true, assets: tab.webAssets },
  });
  loadSaveModules(context);
  check(await vm.runInContext('saveAsSnapshot(snapshot)', context) === false, 'resource-bearing Save As fails explicitly');
  check(calls === 0 && finishes === 1, 'incomplete resource export never opens system picker');
  check(toasts.some(text => text.includes('warn.asset_copy_failed')), 'failure identifies the resource-copy boundary');
  assert.deepEqual(tab, before); checks++;
}
console.log(`PASS: ${checks} Android bridge/shared Save As checks (Node VM; no device claim)`);
