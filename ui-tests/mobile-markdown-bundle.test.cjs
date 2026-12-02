'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { createHash, webcrypto } = require('node:crypto');
const production = fs.readFileSync(path.join(__dirname, '../assets/js/editor/provider-save.js'), 'utf8');
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
// mobile_document_bundle_api accepts only Uuid::hyphenated().to_string():
// 36 ASCII characters, lowercase hex, no application-specific prefix.
const canonicalUuid = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
const clone = value => JSON.parse(JSON.stringify(value));
function barrier() { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; }
// Python's standard ZIP writer produced this stored Markdown/PNG/manifest
// fixture. These tests exercise the production frontend protocol, not Rust
// source authorization or image packaging, which have separate kernel tests.
const zip = Buffer.from('UEsDBBQAAAgAAAAAIQBWQrGAKgAAACoAAAAJAAAA6I2J56i/Lm1k77u/IyBGcm96ZW4gWklQDQohW+WbvueJh10oaW1hZ2VzL3AucG5nKQ0KUEsDBBQAAAAAAAAAIQBqt0RsSgAAAEoAAAAMAAAAaW1hZ2VzL3AucG5niVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGP4z8DwH4QZYAwAR8oH+WdZbrcAAAAASUVORK5CYIJQSwMEFAAAAAAAAAAhAGrlqueqAQAAqgEAABIAAAByZWFkbWQtYnVuZGxlLmpzb257InNjaGVtYSI6MSwiZm9ybWF0IjoicmVhZG1kLW1hcmtkb3duLWJ1bmRsZS12MSIsImRvY3VtZW50Ijoi6I2J56i/Lm1kIiwiZW5jb2RpbmciOiJ1dGYtOC1zaWciLCJsaW5lX2VuZGluZyI6ImNybGYiLCJ0ZXh0X3JldmlzaW9uIjoiYTc0ZjNjN2U2MTViNTBkNjBhMzc2MzA0OGQzNTg0YzQ1ZDcxMjU5NGQ4Y2Y2NzhjODMxMGY0OGQyZTIzY2ZkMyIsImZpbGVzIjpbeyJwYXRoIjoi6I2J56i/Lm1kIiwic2l6ZSI6NDIsInNoYTI1NiI6ImJlM2Y2ZWYzZWQ4NGE5NDBlZTg0MGNiMjQ0NzEzMzExYTRiMWM0ZGNmMWUxMGNhZWQzYjUwMDNiNjMyYWQ0YzQifSx7InBhdGgiOiJpbWFnZXMvcC5wbmciLCJzaXplIjo3NCwic2hhMjU2IjoiZDI4YzEzOWJiYTcxOGQ2MDE1NDk2MGVhY2E3NTUzNWE1Y2M1YjU5ZmUyMTUzZTk5OGEyOTI1MWU4ZTVmNDY2NyJ9XX1QSwECFAMUAAAIAAAAACEAVkKxgCoAAAAqAAAACQAAAAAAAAAAAAAAgAEAAAAA6I2J56i/Lm1kUEsBAhQDFAAAAAAAAAAhAGq3RGxKAAAASgAAAAwAAAAAAAAAAAAAAIABUQAAAGltYWdlcy9wLnBuZ1BLAQIUAxQAAAAAAAAAIQBq5arnqgEAAKoBAAASAAAAAAAAAAAAAACAAcUAAAByZWFkbWQtYnVuZGxlLmpzb25QSwUGAAAAAAMAAwCxAAAAnwIAAAAA', 'base64');
const receipts = [
  { path: '草稿.md', size: 42, sha256: 'be3f6ef3ed84a940ee840cb244713311a4b1c4dcf1e10caed3b5003b632ad4c4' },
  { path: 'images/p.png', size: 74, sha256: 'd28c139bba718d60154960eaca75535a5cc5b59fe2153e998a29251e8e5f4667' },
];

function fixture(options = {}) {
  const locale = options.language || 'en';
  const dictionary = JSON.parse(fs.readFileSync(path.join(__dirname, '../assets/i18n', locale + '.json'), 'utf8'));
  const fallback = JSON.parse(fs.readFileSync(path.join(__dirname, '../assets/i18n/en.json'), 'utf8'));
  const tab = { id: 'bundle-a', path: options.path ?? '/private/资料/草稿.md', name: '草稿.md',
    content: options.content ?? '# Frozen ZIP\r\n![图片](images/p.png)\r\n', original: 'Disk original\r\n', encoding: 'utf-8-sig',
    isDirty: true, recoveryKey: 'file:bundle-a', _recoveryContent: 'Retained newer draft' };
  const head = { document_id: 'review-a', generation: 4, review_revision: 9, revision: 'review-revision',
    content: 'Acknowledged review', changes: [{ id: 'pending-a', decision: 'pending' }] };
  const snapshot = { tab, path: tab.path, content: tab.content, original: tab.original, encoding: tab.encoding, name: tab.name,
    recoveryKey: tab.recoveryKey, assets: options.assets || [], reviewPrepared: options.prepared === true };
  const state = { tabs: [tab], activeTabId: tab.id }, calls = [], choices = [], copies = [], toasts = [];
  const window = { READMD_MOBILE: options.mobile !== false, crypto: webcrypto,
    i18n: { currentLang: locale, t: (key, parameters = {}) => (dictionary[key] || fallback[key] || key)
      .replace(/\{([\w.-]+)\}/g, (match, name) => Object.hasOwn(parameters, name) ? String(parameters[name]) : match) },
    ReadMDReview: { snapshot: () => head, prepareSave: () => assert.fail('copy does not prepare or flush review'),
      finishSave: () => calls.push({ action: 'finish-review' }) },
    ReadMDRecovery: { preserveNativeCopy: async (body, review) => {
      assert.equal(Object.isFrozen(body), true);
      calls.push({ action: 'preserve', content: body.content, review: clone(review) }); return options.preserve !== false;
    } },
    ReadMDNativeSaveDocument: async (blob, name) => {
      calls.push({ action: 'native' }); copies.push({ bytes: Buffer.from(await blob.arrayBuffer()), name, mime: blob.type });
      if (options.holdNative) { options.holdNative.entered.resolve(); await options.holdNative.release.promise; }
      if (options.nativeError) throw Error('/private/native-secret');
      return Object.hasOwn(options, 'outcome') ? options.outcome : { saved: true, exportedCopy: true };
    }
  };
  if (options.noNative) delete window.ReadMDNativeSaveDocument;
  if (options.noDigest) window.crypto = { randomUUID: webcrypto.randomUUID.bind(webcrypto) };
  const context = vm.createContext({ window, state, hasPy: options.hasPy === true, TextEncoder, Uint8Array, Blob, atob, btoa, setTimeout, clearTimeout,
    getActiveTab: () => state.tabs.find(tab => tab.id === state.activeTabId), saveEditOnce() {}, commitDocumentSave: () => assert.fail('copy cannot commit or retarget'),
    saveAsSnapshot: async () => { calls.push({ action: 'desktop' }); return 'desktop-original'; },
    showToast: text => toasts.push(text),
    askChoice: async (title, description, buttons) => {
      choices.push({ title, description, buttons: clone(buttons) });
      if (options.holdChoice) { options.holdChoice.entered.resolve(); await options.holdChoice.release.promise; }
      return options.choice || 'zip';
    },
    apiFetch: async (url, request) => {
      const raw = Buffer.from(request.body), headers = request.headers;
      assert.equal(request.method, 'POST'); assert.equal(headers['Content-Type'], 'application/octet-stream');
      const body = { content: raw.toString('utf8'), encoding: headers['X-ReadMD-Copy-Encoding'],
        revision: headers['X-ReadMD-Copy-Revision'], line_ending: headers['X-ReadMD-Copy-Line-Ending'] };
      assert.equal(body.revision, digest(raw));
      calls.push({ action: url.endsWith('bundle-copy') ? 'bundle' : 'encode', headers: clone(headers), body, rawSize: raw.length });
      if (options.holdRequest) { options.holdRequest.entered.resolve(); await options.holdRequest.release.promise; }
      if (options.transportError) throw Error('/private/api-secret');
      if (url === '/api/document/encode-copy') {
        const bytes = Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), raw]);
        return { ok: true, status: 200, json: async () => ({ ok: true, format: 'markdown', mime: 'text/markdown;charset=utf-8',
          encoding: body.encoding, revision: body.revision, line_ending: body.line_ending, transfer_encoding: 'base64',
          bytes_base64: bytes.toString('base64'), size: bytes.length, sha256: digest(bytes) }) };
      }
      assert.equal(url, '/api/document/bundle-copy');
      assert.deepEqual(Object.keys(headers).sort(), ['Content-Type', 'X-ReadMD-Bundle-Snapshot-Id', 'X-ReadMD-Bundle-Source-Path-B64', 'X-ReadMD-Copy-Encoding', 'X-ReadMD-Copy-Line-Ending', 'X-ReadMD-Copy-Revision']);
      assert.match(headers['X-ReadMD-Bundle-Snapshot-Id'], canonicalUuid, 'production API requires a canonical UUID snapshot header');
      assert.match(headers['X-ReadMD-Bundle-Source-Path-B64'], /^[A-Za-z0-9_-]+$/);
      if (options.error) return { ok: false, status: options.status || 409, json: async () => ({ ok: false, error_code: options.error, error: '/private/service-secret' }) };
      const result = { ok: true, snapshot_id: headers['X-ReadMD-Bundle-Snapshot-Id'], format: 'markdown-bundle', mode: 'artifact',
        mime: 'application/zip', transfer_encoding: 'base64', bytes_base64: zip.toString('base64'), size: zip.length, sha256: digest(zip),
        text_revision: body.revision, encoding: body.encoding, line_ending: body.line_ending, document_path: '草稿.md',
        manifest_sha256: '75de6d989341b870867c860b4a3adc5193f2d27ac6a91eb5b47155e79e3ee089', entries: clone(receipts), image_count: 1,
        exported_copy: true, artifact_only: true };
      options.corrupt?.(result);
      return { ok: true, status: 200, json: async () => result };
    }
  });
  vm.runInContext(production, context);
  return { tab, head, snapshot, state, calls, choices, copies, toasts, fallback, dictionary,
    save: settings => context.saveAsSnapshot(snapshot, settings || {}) };
}

for (const language of ['zh-CN', 'en', 'fr']) test('mobile copy offers explicit Markdown/ZIP/cancel with ' + language + ' localization fallback', async () => {
  const app = fixture({ language, choice: 'cancel' }); const before = clone(app.tab), review = clone(app.head);
  assert.equal(await app.save(), false); assert.deepEqual(app.calls, []);
  assert.deepEqual(app.choices[0].buttons.map(button => button.id), ['markdown', 'zip', 'cancel']);
  assert.equal(app.choices[0].buttons[1].label, app.dictionary['export.copyZip'] || app.fallback['export.copyZip']);
  assert.equal(app.choices[0].description, app.dictionary['export.copyChooseDescription'] || app.fallback['export.copyChooseDescription']);
  assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
});

test('ordinary Markdown remains the encoded single-file path after the explicit choice', async () => {
  const app = fixture({ choice: 'markdown' }), before = clone(app.tab), review = clone(app.head);
  assert.equal(await app.save(), true);
  assert.deepEqual(app.calls.map(call => call.action), ['preserve', 'encode', 'native']);
  assert.equal(app.copies[0].name, '草稿.md'); assert.equal(app.copies[0].mime, 'text/markdown;charset=utf-8');
  assert.deepEqual(app.copies[0].bytes, Buffer.concat([Buffer.from([0xef, 0xbb, 0xbf]), Buffer.from(before.content)]));
  assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
});

test('single-file resource protection and pathless draft saving remain available after format selection', async () => {
  const blocked = fixture({ choice: 'markdown', assets: [{ path: '/private/staged.png' }] });
  assert.equal(await blocked.save(), false); assert.equal(blocked.calls.length, 0); assert.equal(blocked.copies.length, 0);
  const pathless = fixture({ choice: 'markdown', path: '' });
  assert.equal(await pathless.save(), true); assert.equal(pathless.copies[0].name, '草稿.md');
  assert.equal(pathless.tab.isDirty, true); assert.equal(pathless.head.changes[0].decision, 'pending');
});

test('localized bundle failures render one complete message without an unfilled template', async () => {
  for (const language of ['zh-CN', 'en', 'fr']) {
    const app = fixture({ language, error: 'document_bundle_source_changed' }); assert.equal(await app.save(), false);
    const detail = app.dictionary['export.bundleSourceChanged'] || app.fallback['export.bundleSourceChanged'];
    const template = app.dictionary['toast.saveFailed'] || app.fallback['toast.saveFailed'];
    assert.equal(app.toasts.at(-1), template.replace('{error}', detail));
  }
});

test('ZIP verifies its frozen ID, raw body and Unicode source lookup before the final native readback acknowledgement', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = fixture({ holdNative: gate });
  const before = clone(app.tab), review = clone(app.head), saving = app.save(); await gate.entered.promise;
  const request = app.calls.find(call => call.action === 'bundle');
  assert.equal(request.headers['X-ReadMD-Bundle-Source-Path-B64'], Buffer.from(before.path).toString('base64url'));
  assert.equal(request.body.content, before.content); assert.equal(request.body.line_ending, 'crlf');
  assert.equal(request.body.encoding, before.encoding); assert.equal(request.rawSize, Buffer.byteLength(before.content));
  assert.deepEqual(app.calls.map(call => call.action), ['preserve', 'bundle', 'native']);
  assert.deepEqual(app.copies[0], { name: '草稿.zip', mime: 'application/zip', bytes: zip });
  assert.equal(app.toasts.some(text => text.includes(app.dictionary['toast.exportSuccess'])), false);
  gate.release.resolve(); assert.equal(await saving, true);
  assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
  assert.ok(app.toasts.at(-1).includes(app.dictionary['storage.draftKept']));
});

test('ZIP snapshot headers follow the production API canonical UUID contract', async () => {
  const app = fixture(); const saved = await app.save();
  const id = app.calls.find(call => call.action === 'bundle').headers['X-ReadMD-Bundle-Snapshot-Id'];
  assert.match(id, canonicalUuid); assert.equal(id.length, 36); assert.equal(saved, true);
  const foreign = fixture({ corrupt: result => { result.snapshot_id = '00000000-0000-4000-8000-000000000001'; } });
  assert.equal(await foreign.save(), false); assert.equal(foreign.copies.length, 0, 'another valid UUID does not identify this frozen copy');
});

test('ZIP raw requests preserve LF, CRLF, CR, mixed endings and an actual leading FEFF', async () => {
  for (const [content, ending] of [['x\n', 'lf'], ['x\r\n', 'crlf'], ['x\r', 'cr'], ['x\r\ny\nz\r', 'mixed'], ['\ufeffx\r\n', 'crlf'], ['single line', 'none']]) {
    const app = fixture({ content }); assert.equal(await app.save(), true);
    const request = app.calls.find(call => call.action === 'bundle');
    assert.equal(request.body.content, content); assert.equal(request.rawSize, Buffer.byteLength(content));
    assert.equal(request.body.line_ending, ending); assert.equal(request.body.revision, digest(Buffer.from(content)));
  }
});

test('a copy never clears an uncertain original-save marker or pending review', async () => {
  for (const choice of ['markdown', 'zip']) {
    const app = fixture({ choice });
    app.head.provider_save = { operation_id: 'in-flight-original', phase: 'publication_unknown', retained: true, can_retry_write: false };
    const before = clone(app.head); assert.equal(await app.save(), true);
    assert.deepEqual(app.head, before); assert.equal(app.tab.isDirty, true);
    assert.equal(app.calls.some(call => call.action === 'finish-review'), false);
  }
});

test('the body and review watermark are frozen before the chooser, while newer typing and a different tab remain intact', async () => {
  for (const stage of ['holdChoice', 'holdRequest', 'holdNative']) {
    const gate = { entered: barrier(), release: barrier() }, app = fixture({ [stage]: gate });
    const body = app.snapshot.content, review = clone(app.head), saving = app.save(); await gate.entered.promise;
    app.snapshot.content = app.tab.content = 'Typing after the Save As click'; app.snapshot.path = '/different/source.md';
    app.head.content = 'New acknowledged review'; app.head.generation++;
    const other = { id: 'other', content: 'Other draft', isDirty: true };
    app.state.tabs.push(other); app.state.activeTabId = other.id;
    gate.release.resolve(); assert.equal(await saving, true);
    assert.equal(app.calls.find(call => call.action === 'bundle').body.content, body);
    assert.equal(app.calls.find(call => call.action === 'preserve').review.generation, review.generation);
    assert.equal(app.tab.content, 'Typing after the Save As click'); assert.equal(app.tab.isDirty, true);
    assert.equal(app.tab._recoveryContent, 'Retained newer draft'); assert.equal(other.content, 'Other draft');
    assert.equal(app.head.content, 'New acknowledged review'); assert.equal(app.head.changes[0].decision, 'pending');
  }
});

test('pathless drafts, staged assets and failed retention stop explicitly before packaging without changing review', async () => {
  for (const options of [{ path: '' }, { assets: [{ path: '/private/staged.png' }] }, { preserve: false }, { noNative: true }]) {
    const app = fixture(options), before = clone(app.tab), review = clone(app.head);
    assert.equal(await app.save(), false); assert.equal(app.copies.length, 0);
    assert.equal(app.calls.some(call => call.action === 'bundle'), false);
    assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
    if (options.path === '') assert.ok(app.toasts.at(-1).includes(app.dictionary['export.bundlePathRequired']));
    if (options.assets) assert.ok(app.toasts.at(-1).includes(app.dictionary['export.bundleStagedUnsupported']));
  }
});

for (const code of ['document_bundle_source_changed', 'document_bundle_resource_changed', 'copy_snapshot_changed', 'document_bundle_not_authorized',
  'document_bundle_resource_missing', 'document_bundle_unsupported_reference', 'document_bundle_unsupported_image', 'document_bundle_encoding',
  'document_bundle_budget', 'document_bundle_path_conflict', 'document_bundle_invalid', 'unknown_private_error']) test('ZIP safely reports ' + code + ' without re-reading or retrying a different source', async () => {
  const app = fixture({ error: code }), before = clone(app.tab), review = clone(app.head);
  assert.equal(await app.save(), false); assert.equal(app.copies.length, 0);
  assert.equal(app.calls.filter(call => call.action === 'bundle').length, 1);
  assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
  assert.equal(app.toasts.some(text => /secret|directory_import_|document_bundle_|unknown_private/.test(text)), false);
});

test('unavailable endpoint, server cancellation and lost transport never claim a saved or canceled destination', async () => {
  for (const options of [{ error: 'missing', status: 404 }, { error: 'cancelled' }, { transportError: true }, { noDigest: true }]) {
    const app = fixture(options), before = clone(app.tab); assert.equal(await app.save(), false);
    assert.equal(app.copies.length, 0); assert.deepEqual(app.tab, before);
    if (options.status === 404) assert.ok(app.toasts.at(-1).includes(app.dictionary['export.bundleUnavailable']));
    if (options.error === 'cancelled') assert.equal(app.toasts.length, 0);
    assert.equal(app.toasts.some(text => text.includes('secret')), false);
  }
});

test('foreign or malformed ZIP receipts never open a system picker', async () => {
  for (const corrupt of [r => { r.snapshot_id = 'foreign'; }, r => { r.format = 'epub'; }, r => { r.mode = 'preview'; },
    r => { r.mime = 'text/markdown'; }, r => { r.encoding = 'utf-8'; }, r => { r.text_revision = '0'.repeat(64); },
    r => { r.line_ending = 'lf'; }, r => { r.transfer_encoding = 'utf8'; }, r => { r.exported_copy = false; }, r => { r.artifact_only = false; },
    r => { r.saved = true; }, r => { r.review = {}; }, r => { r.sha256 = '0'.repeat(64); }, r => { r.manifest_sha256 = ''; },
    r => { r.size++; }, r => { r.size = 32 * 1024 * 1024 + 1; }, r => { r.image_count = 0; }, r => { r.image_count = 65; },
    r => { r.document_path = '../secret'; }, r => { r.entries[1].path = '/private/image.png'; }, r => { r.entries[1].size = 8 * 1024 * 1024 + 1; },
    r => { r.entries[1].sha256 = 'invalid'; }, r => { r.entries[1].path = r.entries[0].path; }, r => { r.bytes_base64 = '%%%%'; },
    r => { const bytes = Buffer.from(zip); bytes[0] = 0; r.bytes_base64 = bytes.toString('base64'); r.sha256 = digest(bytes); },
    r => { const bytes = zip.subarray(0, zip.length - 1); r.size = bytes.length; r.bytes_base64 = bytes.toString('base64'); r.sha256 = digest(bytes); },
  ]) {
    const app = fixture({ corrupt }), before = clone(app.tab), review = clone(app.head);
    assert.equal(await app.save(), false); assert.equal(app.copies.length, 0);
    assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
    assert.equal(app.toasts.some(text => text.includes('secret')), false);
  }
});

test('picker cancel, unknown native acknowledgements, readback failure and exit requests retain the dirty reviewed draft', async () => {
  for (const options of [{ outcome: { canceled: true } }, { outcome: null }, { outcome: { saved: true } }, { nativeError: true }, {}]) {
    const app = fixture(options), before = clone(app.tab), review = clone(app.head);
    assert.equal(await app.save({ exitAfterSave: true }), false);
    assert.deepEqual(app.tab, before); assert.deepEqual(app.head, review);
    assert.equal(app.toasts.some(text => text.includes('native-secret')), false);
    if (options.nativeError) assert.ok(app.toasts.at(-1).includes(app.dictionary['export.bundleDestinationUnverified']));
  }
});

test('copy cancellation releases only a reservation owned by its incoming snapshot', async () => {
  for (const prepared of [false, true]) {
    const app = fixture({ choice: 'cancel', prepared }); assert.equal(await app.save(), false);
    assert.deepEqual(app.calls.map(call => call.action), prepared ? ['finish-review'] : []);
  }
});

test('desktop save-as and existing non-mobile native copy do not show the mobile choice', async () => {
  const desktop = fixture({ hasPy: true, mobile: false }); assert.equal(await desktop.save(), 'desktop-original');
  assert.equal(desktop.choices.length, 0); assert.deepEqual(desktop.calls.map(call => call.action), ['desktop']);
  const native = fixture({ mobile: false }); assert.equal(await native.save(), true);
  assert.equal(native.choices.length, 0); assert.equal(native.copies[0].name, '草稿.md');
});
