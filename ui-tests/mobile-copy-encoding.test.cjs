'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createHash, webcrypto } = require('node:crypto');
const source = fs.readFileSync(path.join(__dirname, '../assets/js/editor/provider-save.js'), 'utf8');
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const clone = value => JSON.parse(JSON.stringify(value));
function barrier() { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; }
function encoded(text, encoding) {
  if (encoding === 'utf-8') return Buffer.from(text);
  if (encoding === 'utf-8-sig') return Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), Buffer.from(text)]);
  if (encoding === 'utf-16-le') return Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(text, 'utf16le')]);
  if (encoding === 'utf-16-be') return Buffer.concat([Buffer.from([0xfe, 0xff]), Buffer.from(text, 'utf16le').swap16()]);
  if (encoding === 'gbk' && text === '中文\r\n') return Buffer.from('d6d0cec40d0a', 'hex');
  throw Error('Fixture encoding not implemented: ' + encoding);
}
function ending(text) {
  const rest = text.replace(/\r\n/g, '');
  const kinds = [text.includes('\r\n') && 'crlf', rest.includes('\r') && 'cr', rest.includes('\n') && 'lf'].filter(Boolean);
  return kinds.length > 1 ? 'mixed' : kinds[0] || 'none';
}
function fixture(options = {}) {
  const tab = { id: 'a', path: 'private-copy.md', name: options.name || 'Note.md', content: options.content || '中文\r\n',
    original: 'old text\r\n', encoding: options.encoding || 'utf-8-sig', isDirty: true };
  const head = { document_id: 'review-a', generation: 2, review_revision: 3, revision: 'old-review-revision',
    content: 'older acknowledged body', changes: [{ id: 'change-a', decision: 'pending' }] };
  const state = { tabs: [tab], file: tab.path }, calls = [], copied = [], toasts = [];
  const snapshot = { tab, id: tab.id, path: tab.path, content: tab.content, original: tab.original, name: tab.name,
    encoding: tab.encoding, recoveryKey: 'file:a', assets: options.assets || [], reviewPrepared: options.prepared === true };
  const window = { READMD_MOBILE: true, crypto: webcrypto,
    i18n: { currentLang: 'en', t: (key, params) => key + (params ? JSON.stringify(params) : '') },
    ReadMDReview: { snapshot: () => head, prepareSave: () => { throw Error('Copy must not flush or prepare review'); },
      finishSave: () => calls.push({ action: 'finish-review-reservation' }) },
    ReadMDRecovery: { preserveNativeCopy: async (frozen, review) => {
      assert.equal(Object.isFrozen(frozen), true);calls.push({ action: 'preserve', content: frozen.content, review: clone(review) });
      return options.preserve !== false;
    } },
    ReadMDNativeSaveDocument: async (blob, name) => {
      calls.push({ action: 'native' });copied.push({ bytes: Buffer.from(await blob.arrayBuffer()), name, mime: blob.type });
      if (options.nativeError) throw Error('provider write failed');
      return options.outcome || { saved: true, exportedCopy: true };
    }
  };
  const context = vm.createContext({ window, state, hasPy: false, TextEncoder, Uint8Array, Blob, atob, setTimeout, clearTimeout,
    getActiveTab: () => tab, saveEditOnce: async () => false, commitDocumentSave: () => { throw Error('Copy cannot commit or retarget'); },
    saveAsSnapshot: async () => { throw Error('Native copy must use its own path'); },
    askChoice: async () => 'markdown',
    confirmAction: async choice => {
      calls.push({ action: 'confirm-utf8', choice });
      if (options.holdConfirm) { options.holdConfirm.entered.resolve();await options.holdConfirm.release.promise; }
      return options.confirm === true;
    },
    showToast: value => toasts.push(value),
    apiFetch: async (url, request) => {
      assert.equal(url, '/api/document/encode-copy');assert.equal(request.method, 'POST');
      assert.equal(request.headers['Content-Type'], 'application/octet-stream');
      assert.deepEqual(Object.keys(request.headers).sort(), ['Content-Type', 'X-ReadMD-Copy-Encoding', 'X-ReadMD-Copy-Format', 'X-ReadMD-Copy-Line-Ending', 'X-ReadMD-Copy-Revision']);
      const input = Buffer.from(request.body), body = { content: input.toString('utf8'), encoding: request.headers['X-ReadMD-Copy-Encoding'],
        revision: request.headers['X-ReadMD-Copy-Revision'], line_ending: request.headers['X-ReadMD-Copy-Line-Ending'], format: request.headers['X-ReadMD-Copy-Format'] };
      assert.deepEqual(input, Buffer.from(body.content));calls.push({ action: 'encode', body, rawSize: input.length });
      assert.deepEqual(Object.keys(body).sort(), ['content', 'encoding', 'format', 'line_ending', 'revision']);
      assert.equal(body.revision, hash(Buffer.from(body.content)));assert.equal(body.line_ending, ending(body.content));
      if (options.hold) { options.hold.entered.resolve();await options.hold.release.promise; }
      const failure = typeof options.error === 'function' ? options.error(body) : options.error;
      if (failure) return { ok: false, json: async () => ({ ok: false, error_code: failure }) };
      const bytes = encoded(body.content, body.encoding);
      const charset = { 'utf-8-sig': 'utf-8', 'utf-16-le': 'utf-16le', 'utf-16-be': 'utf-16be' }[body.encoding] || body.encoding;
      const result = { ok: true, format: body.format, revision: body.revision, encoding: body.encoding, line_ending: body.line_ending,
        mime: (body.format === 'text' ? 'text/plain' : 'text/markdown') + ';charset=' + charset,
        transfer_encoding: 'base64', bytes_base64: bytes.toString('base64'), size: bytes.length, sha256: hash(bytes) };
      options.corrupt?.(result);
      return { ok: true, json: async () => result };
    }
  });
  vm.runInContext(source, context);
  return { tab, head, snapshot, state, calls, copied, toasts,
    save: settings => context.saveAsSnapshot(snapshot, settings || {}) };
}

test('mobile save-as sends the exact encoded bytes and keeps pending review and dirty state', async () => {
  for (const encoding of ['utf-8-sig', 'utf-16-le', 'utf-16-be', 'gbk']) {
    const app = fixture({ encoding }), before = clone(app.head);
    assert.equal(await app.save(), true);
    assert.deepEqual(app.copied[0].bytes, encoded(app.snapshot.content, encoding));
    assert.deepEqual(app.calls.map(call => call.action), ['preserve', 'encode', 'native']);
    assert.deepEqual(app.head, before);assert.equal(app.tab.isDirty, true);assert.equal(app.tab.path, 'private-copy.md');
    assert.equal(app.head.changes[0].decision, 'pending');
  }
});
test('LF CRLF CR mixed endings and a genuine leading FEFF are never normalized again', async () => {
  for (const content of ['x\n', 'x\r\n', 'x\r', 'x\r\ny\nz\r', '\ufeffx\r\n', 'single line']) {
    const app = fixture({ content, name: 'Note.TXT' });assert.equal(await app.save(), true);
    assert.deepEqual(app.copied[0].bytes, encoded(content, 'utf-8-sig'));
    assert.equal(app.copied[0].mime, 'text/plain;charset=utf-8');
  }
});
test('LF-dense frozen input uses raw bytes rather than an over-limit JSON envelope', async () => {
  const content = '\n'.repeat(16 * 1024 * 1024 + 1), app = fixture({ content, encoding: 'utf-8' });
  assert.ok(Buffer.byteLength(JSON.stringify({ content })) > 32 * 1024 * 1024);
  assert.equal(await app.save(), true);assert.equal(app.calls.find(call => call.action === 'encode').rawSize, content.length);
  assert.deepEqual(app.copied[0].bytes, Buffer.from(content));
});
test('later typing and newer review do not replace an in-flight frozen copy', async () => {
  const entered = barrier(), release = barrier(), app = fixture({ encoding: 'utf-16-le', hold: { entered, release } });
  const original = app.snapshot.content, saving = app.save();await entered.promise;
  app.snapshot.content = app.tab.content = 'new typing';app.snapshot.encoding = 'utf-8';
  app.head.content = 'new review';app.head.generation++;
  release.resolve();assert.equal(await saving, true);
  assert.deepEqual(app.copied[0].bytes, encoded(original, 'utf-16-le'));
  assert.equal(app.tab.content, 'new typing');assert.equal(app.head.content, 'new review');
  assert.equal(app.head.changes[0].decision, 'pending');
});
test('stale metadata, invalid transport, size, and digest never reach a system save', async () => {
  for (const corrupt of [r => { r.revision = 'stale'; }, r => { r.line_ending = 'lf'; }, r => { r.encoding = 'utf-8'; },
    r => { r.format = 'text'; }, r => { r.mime = 'application/octet-stream'; }, r => { r.transfer_encoding = 'utf-8'; },
    r => { r.size++; }, r => { r.sha256 = '0'.repeat(64); }, r => { r.bytes_base64 = '%%%%'; }]) {
    const app = fixture({ corrupt, prepared: true }), before = clone(app.head);
    assert.equal(await app.save(), false);assert.equal(app.copied.length, 0);assert.deepEqual(app.head, before);
    assert.equal(app.tab.isDirty, true);assert.equal(app.calls.at(-1).action, 'finish-review-reservation');
  }
});
test('lossless encoding failures never fall back to UTF-8 or accept review', async () => {
  for (const error of ['encoding_unrepresentable', 'copy_encoding_not_lossless', 'unsupported_encoding']) {
    const app = fixture({ encoding: 'gbk', error });assert.equal(await app.save(), false);
    assert.equal(app.copied.length, 0);assert.equal(app.calls.filter(call => call.action === 'encode').length, 1);
    assert.equal(app.calls.find(call => call.action === 'encode').body.encoding, 'gbk');
    assert.equal(app.head.changes[0].decision, 'pending');assert.equal(app.tab.isDirty, true);
  }
});
test('only explicit UTF-8 consent re-encodes the same frozen body and keeps the original encoding', async () => {
  const entered = barrier(), release = barrier(), original = 'GBK cannot represent 😀\r\n';
  const app = fixture({ encoding: 'gbk', content: original, confirm: true, holdConfirm: { entered, release },
    error: body => body.encoding === 'gbk' ? 'encoding_unrepresentable' : null });
  const saving = app.save();await entered.promise;app.snapshot.content = app.tab.content = 'new typing after prompt';
  release.resolve();assert.equal(await saving, true);
  const requests = app.calls.filter(call => call.action === 'encode').map(call => call.body);
  assert.deepEqual(requests.map(body => body.encoding), ['gbk', 'utf-8']);
  assert.ok(requests.every(body => body.content === original && body.revision === hash(Buffer.from(original))));
  assert.deepEqual(app.copied[0].bytes, Buffer.from(original));assert.equal(app.tab.encoding, 'gbk');
  assert.equal(app.tab.content, 'new typing after prompt');assert.equal(app.head.changes[0].decision, 'pending');
  const canceled = fixture({ encoding: 'gbk', error: 'encoding_unrepresentable', confirm: false });
  assert.equal(await canceled.save(), false);assert.equal(canceled.copied.length, 0);
  assert.equal(canceled.calls.filter(call => call.action === 'encode').length, 1);assert.equal(canceled.tab.encoding, 'gbk');
});
test('failed retention, cancellation, provider failure, and exit-after-save all keep the draft', async () => {
  const failed = fixture({ preserve: false });assert.equal(await failed.save(), false);
  assert.deepEqual(failed.calls.map(call => call.action), ['preserve']);
  for (const options of [{ outcome: { canceled: true } }, { nativeError: true }, { outcome: { saved: true } }, {}]) {
    const app = fixture(options), before = clone(app.head);
    assert.equal(await app.save({ exitAfterSave: true }), false);assert.deepEqual(app.head, before);
    assert.equal(app.tab.isDirty, true);assert.equal(app.tab.path, 'private-copy.md');
  }
});
