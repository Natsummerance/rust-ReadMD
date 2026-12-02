#!/usr/bin/env node
// Offline contract replay: actual Rust dispatch response -> production editor,
// recovery and Android JS bridge -> production JVM ExportStore. No SAF claim.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';
import { fileURLToPath } from 'node:url';
import { createHash, webcrypto } from 'node:crypto';
import { spawn, spawnSync } from 'node:child_process';
import { createInterface } from 'node:readline';

const repository = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const workspace = repository.includes(path.sep + '.readmd-local' + path.sep)
  ? repository.slice(0, repository.indexOf(path.sep + '.readmd-local' + path.sep)) : repository;
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
const copy = value => JSON.parse(JSON.stringify(value));
const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const canonicalUuid = /^[a-f0-9]{8}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{4}-[a-f0-9]{12}$/;
const sourceNames = ['assets/js/editor/provider-save.js', 'assets/js/features/document-history.js',
  'packages/mobile/android/web/export-bridge.js', 'packages/mobile/android/src/org/readmd/mobile/ExportStore.java',
  'packages/mobile/android/src/org/readmd/mobile/DocumentExport.java',
  'packages/mobile/android/test/BundleArtifactStoreHarness.java', 'ui-tests/mobile-markdown-bundle-real.mjs'];
const options = {};
for (let at = 2; at < process.argv.length; at++) {
  const key = process.argv[at];
  assert.ok(['--fixture', '--work-parent', '--java-home', '--prepare-only'].includes(key), 'unknown option');
  options[key] = key === '--prepare-only' ? true : process.argv[++at];
  assert.notEqual(options[key], undefined, 'missing option value');
}

function bytes64(value) {
  assert.equal(typeof value, 'string');
  const bytes = Buffer.from(value, 'base64');
  assert.equal(bytes.toString('base64'), value, 'fixture uses canonical base64');
  return bytes;
}
function headerMap(headers) {
  return Object.fromEntries((Array.isArray(headers) ? headers : Object.entries(headers)).map(([key, value]) => [key.toLowerCase(), value]));
}
function safeEntry(name) {
  return typeof name === 'string' && name && !/[\\:\x00-\x1f\x7f]/.test(name) &&
    name.split('/').every(part => part && part !== '.' && part !== '..');
}
function crc32(bytes) {
  let value = 0xffffffff;
  for (const byte of bytes) {
    value ^= byte;
    for (let bit = 0; bit < 8; bit++) value = value >>> 1 ^ (value & 1 ? 0xedb88320 : 0);
  }
  return (value ^ 0xffffffff) >>> 0;
}
function storedArchive(bytes) {
  // Read exact stored entries in memory; never extract caller-controlled paths.
  assert.ok(bytes.length >= 22 && bytes.length <= 32 * 1024 * 1024);
  const end = bytes.length - 22;
  assert.equal(bytes.readUInt32LE(end), 0x06054b50);
  assert.equal(bytes.readUInt16LE(end + 4), 0); assert.equal(bytes.readUInt16LE(end + 6), 0);
  const count = bytes.readUInt16LE(end + 10), centralSize = bytes.readUInt32LE(end + 12), central = bytes.readUInt32LE(end + 16);
  assert.equal(bytes.readUInt16LE(end + 8), count); assert.equal(bytes.readUInt16LE(end + 20), 0);
  assert.ok(count >= 2 && count <= 66); assert.equal(central + centralSize, end);
  const entries = new Map(), folded = new Set();
  let position = central, localEnd = 0;
  for (let at = 0; at < count; at++) {
    assert.equal(bytes.readUInt32LE(position), 0x02014b50);
    const flags = bytes.readUInt16LE(position + 8), method = bytes.readUInt16LE(position + 10);
    const crc = bytes.readUInt32LE(position + 16), compressed = bytes.readUInt32LE(position + 20), size = bytes.readUInt32LE(position + 24);
    const nameSize = bytes.readUInt16LE(position + 28), extraSize = bytes.readUInt16LE(position + 30), commentSize = bytes.readUInt16LE(position + 32);
    const local = bytes.readUInt32LE(position + 42), nameBytes = bytes.subarray(position + 46, position + 46 + nameSize), name = utf8.decode(nameBytes);
    assert.ok(safeEntry(name)); assert.equal(entries.has(name), false); assert.equal(folded.has(name.toLowerCase()), false);
    folded.add(name.toLowerCase()); assert.equal(flags & ~0x800, 0); assert.equal(method, 0); assert.equal(compressed, size);
    assert.equal(bytes.readUInt16LE(position + 34), 0); assert.equal(local, localEnd);
    assert.equal(bytes.readUInt32LE(local), 0x04034b50); assert.equal(bytes.readUInt16LE(local + 6), flags);
    assert.equal(bytes.readUInt16LE(local + 8), 0); assert.equal(bytes.readUInt32LE(local + 14), crc);
    assert.equal(bytes.readUInt32LE(local + 18), size); assert.equal(bytes.readUInt32LE(local + 22), size);
    const localNameSize = bytes.readUInt16LE(local + 26), localExtraSize = bytes.readUInt16LE(local + 28);
    assert.deepEqual(bytes.subarray(local + 30, local + 30 + localNameSize), nameBytes);
    const start = local + 30 + localNameSize + localExtraSize, payload = bytes.subarray(start, start + size);
    localEnd = start + size; assert.ok(localEnd <= central); assert.equal(payload.length, size); assert.equal(crc32(payload), crc);
    entries.set(name, payload); position += 46 + nameSize + extraSize + commentSize;
  }
  assert.equal(position, end); assert.equal(localEnd, central);
  return entries;
}

function normalizeFixture(fixture) {
  assert.equal(fixture.schema, 1);
  assert.equal(fixture.transport, 'in-process-routed-request-response'); assert.equal(fixture.network_http, false);
  assert.equal(fixture.request.method, 'POST'); assert.equal(fixture.request.path, '/api/document/bundle-copy');
  const requestHeaders = headerMap(fixture.request.headers), raw = bytes64(fixture.request.body_base64);
  const result = typeof fixture.response.body === 'string' ? JSON.parse(fixture.response.body) : fixture.response.body;
  if (fixture.response.body_base64) assert.deepEqual(JSON.parse(utf8.decode(bytes64(fixture.response.body_base64))), result);
  assert.equal(fixture.response.status, 200); assert.equal(result.ok, true);
  const id = requestHeaders['x-readmd-bundle-snapshot-id']; assert.match(id, canonicalUuid); assert.equal(result.snapshot_id, id);
  assert.equal(requestHeaders['content-type'], 'application/octet-stream'); assert.equal(hash(raw), requestHeaders['x-readmd-copy-revision']);
  assert.equal(result.text_revision, hash(raw)); assert.equal(result.encoding, requestHeaders['x-readmd-copy-encoding']);
  assert.equal(result.line_ending, requestHeaders['x-readmd-copy-line-ending']);
  const sourcePath = utf8.decode(Buffer.from(requestHeaders['x-readmd-bundle-source-path-b64'], 'base64url'));
  assert.equal(Buffer.from(sourcePath).toString('base64url'), requestHeaders['x-readmd-bundle-source-path-b64']);
  assert.ok(path.isAbsolute(sourcePath)); if (fixture.source?.path) assert.equal(sourcePath, fixture.source.path);
  const zip = bytes64(result.bytes_base64); assert.equal(zip.length, result.size); assert.equal(hash(zip), result.sha256);
  const entries = storedArchive(zip), manifestBytes = entries.get('readmd-bundle.json'); assert.ok(manifestBytes);
  assert.equal(hash(manifestBytes), result.manifest_sha256);
  const manifest = JSON.parse(utf8.decode(manifestBytes));
  assert.equal(manifest.schema, 1); assert.equal(manifest.format, 'readmd-markdown-bundle-v1');
  assert.equal(manifest.document, result.document_path); assert.equal(manifest.encoding, result.encoding);
  assert.equal(manifest.line_ending, result.line_ending); assert.equal(manifest.text_revision, hash(raw));
  assert.deepEqual(manifest.files, result.entries); assert.equal(entries.size, result.entries.length + 1);
  assert.equal(result.entries.length, result.image_count + 1);
  for (const receipt of result.entries) {
    const bytes = entries.get(receipt.path); assert.ok(bytes); assert.equal(bytes.length, receipt.size); assert.equal(hash(bytes), receipt.sha256);
  }
  assert.ok(Array.isArray(fixture.expected_files) && fixture.expected_files.length === entries.size,
    'real producer must provide independent exact expected document/image bytes');
  assert.deepEqual(fixture.expected_files.map(file => file.path).sort(), [...entries.keys()].sort());
  for (const expected of fixture.expected_files) {
    const expectedBytes = bytes64(expected.bytes_base64);
    assert.ok(safeEntry(expected.path)); assert.deepEqual(entries.get(expected.path), expectedBytes);
    if (expected.sha256) assert.equal(hash(expectedBytes), expected.sha256);
    if (expected.size !== undefined) assert.equal(expectedBytes.length, expected.size);
  }
  assert.ok(fixture.source?.bytes_base64, 'real producer includes unchanged raw source');
  assert.equal(hash(bytes64(fixture.source.bytes_base64)), fixture.source.sha256);
  assert.ok(fixture.review?.before && fixture.review?.after, 'real producer includes actual pending review before/after');
  assert.deepEqual(fixture.review.after, fixture.review.before, 'real Rust pending review is retained');
  assert.ok(fixture.review.before.changes.some(change => change.decision === 'pending'), 'fixture exercises real pending AI review');
  const backendNames = ['server.rs', 'mobile_document_bundle_api.rs', 'mobile_document_bundle_api_tests.rs', 'mobile_document_bundle.rs', 'document_copy.rs', 'lib.rs'];
  assert.deepEqual(Object.keys(fixture.source_sha256).sort(), backendNames.sort());
  for (const [name, digest] of Object.entries(fixture.source_sha256)) {
    assert.equal(hash(fs.readFileSync(path.join(repository, 'rust/readmd-kernel/src', name))), digest, 'real response producer uses current frozen backend source');
  }
  assert.equal(result.saved, undefined); assert.equal(result.review, undefined);
  assert.equal(result.exported_copy, true); assert.equal(result.artifact_only, true);
  return { fixture, requestHeaders, raw, text: utf8.decode(raw), result, id, sourcePath, zip, entries };
}

async function javaWorker(classes, directory, mode, java) {
  fs.mkdirSync(directory); fs.writeFileSync(path.join(directory, '.owned-bundle-native-host'), 'synthetic native store target only\n');
  const child = spawn(java, ['-Xmx128m', '-Djava.awt.headless=true', '-cp', classes, 'org.readmd.mobile.BundleArtifactStoreHarness', directory, mode],
    { stdio: ['pipe', 'pipe', 'pipe'] });
  const pending = new Map(); let sequence = 0, errorOutput = '';
  child.stderr.setEncoding('utf8'); child.stderr.on('data', text => { errorOutput += text; });
  const exited = new Promise(resolve => child.once('exit', (code, signal) => resolve({ code, signal })));
  const failPending = error => { for (const task of pending.values()) { clearTimeout(task.timer); task.reject(error); } pending.clear(); };
  child.once('error', failPending);
  child.once('exit', () => failPending(Error('owned_native_worker_exited')));
  createInterface({ input: child.stdout }).on('line', line => {
    const [id, status, encoded] = line.split('\t'), task = pending.get(id);
    if (!task) return;
    pending.delete(id); clearTimeout(task.timer);
    const result = utf8.decode(bytes64(encoded));
    status === 'ok' ? task.resolve(result) : task.reject(Error(result));
  });
  const command = (action, values = []) => new Promise((resolve, reject) => {
    const id = String(++sequence), timer = setTimeout(() => { pending.delete(id); reject(Error('owned_java_worker_timeout')); }, 20000);
    pending.set(id, { resolve, reject, timer });
    child.stdin.write([action, id, ...values].join('\t') + '\n');
  });
  return { directory, mode, command, async close() {
    try { await command('close'); } finally {
      child.stdin.end();
      let timer;
      const status = await Promise.race([exited, new Promise(resolve => { timer = setTimeout(() => { child.kill('SIGTERM'); resolve({ code: null, signal: 'timeout' }); }, 5000); })]);
      clearTimeout(timer); fs.writeFileSync(path.join(directory, 'java-stderr.log'), errorOutput);
      for (const task of pending.values()) { clearTimeout(task.timer); task.reject(Error('worker_closed')); } pending.clear();
      assert.equal(status.code, 0, 'owned native worker exits cleanly');
    }
  } };
}

async function scenario(candidate, directory, worker) {
  const { fixture, raw, result, id, sourcePath, zip, text, requestHeaders } = candidate;
  const latestText = fixture.editor?.latest_content ?? text + '\r\nNEWER RETAINED DRAFT\r\n';
  const historyFirst = fixture.history?.[0]?.request;
  const watermark = historyFirst?.context?.review ?? { document_id: fixture.review?.before?.document_id || 'synthetic-frontend-review',
    generation: fixture.review?.before?.generation ?? 4, review_revision: fixture.review?.before?.review_revision ?? 9,
    revision: fixture.review?.before?.revision || hash(Buffer.from('synthetic acknowledged review')) };
  const review = { ...(copy(fixture.review?.before || {})), ...watermark };
  if (!Array.isArray(review.changes)) review.changes = [{ id: 'synthetic-pending', decision: 'pending' }];
  const reviewBefore = copy(review), tab = { id: 'real-bundle-tab', path: sourcePath,
    dir: historyFirst?.context?.dir ?? path.dirname(sourcePath), name: historyFirst?.name || path.basename(sourcePath),
    content: text, original: fixture.draft?.original ?? 'synthetic unchanged disk base', encoding: result.encoding, isDirty: true,
    recoveryKey: historyFirst?.key || 'file:real-bundle-tab', webAssets: [], _recoveryContent: 'earlier retained draft' };
  const snapshot = { tab, path: tab.path, content: text, original: tab.original, encoding: tab.encoding, name: tab.name,
    recoveryKey: tab.recoveryKey, assets: [], dir: tab.dir };
  const state = { tabs: [tab], activeTabId: tab.id, editing: true }, journal = path.join(directory, 'recovery-journal.jsonl');
  const messages = [], calls = [], toasts = [], handlers = new Map(), asynchronousFailures = [];
  let historyIndex = 0, nativeSavedAcknowledged = false, observedOutcome = null, scenarioFailure = null;
  const dictionary = JSON.parse(fs.readFileSync(path.join(repository, 'assets/i18n/zh-CN.json')));
  const fallback = JSON.parse(fs.readFileSync(path.join(repository, 'assets/i18n/en.json')));
  const window = { READMD_MOBILE: true, crypto: { subtle: webcrypto.subtle, randomUUID: () => id },
    i18n: { currentLang: 'zh-CN', t: (key, parameters = {}) => (dictionary[key] || fallback[key] || key)
      .replace(/\{([\w.-]+)\}/g, (match, name) => Object.hasOwn(parameters, name) ? String(parameters[name]) : match) },
    ReadMDReview: { snapshot: () => review, prepareSave: () => assert.fail('copy cannot prepare/accept review'),
      finishSave: () => assert.fail('copy cannot finish original save') },
    addEventListener: (type, callback) => handlers.set(type, callback),
    removeEventListener: (type, callback) => { if (handlers.get(type) === callback) handlers.delete(type); },
    dispatchEvent() {},
  };
  window.top = window;
  const port = { start() {}, close() {}, postMessage(encoded) {
    const message = JSON.parse(encoded); messages.push({ action: message.action, size: message.size, index: message.index,
      chunk_size: message.data ? bytes64(message.data).length : undefined });
    // Parameters belong only to their own action. A chunk deliberately has no
    // name/size, so eagerly constructing begin arguments would test a broken
    // transport fixture instead of the production bridge.
    const action = message.action;
    let values;
    switch (action) {
      case 'begin': values = [Buffer.from(message.name).toString('base64'), String(message.size)]; break;
      case 'chunk': values = [message.transfer, String(message.index), message.data]; break;
      case 'save': values = [message.transfer, String(message.chunks)]; break;
      case 'cancel': values = [message.transfer]; break;
      default: assert.fail('only native export operations are used');
    }
    worker.command(action, values).then(value => {
      let reply = { accepted: true };
      if (action === 'begin') reply = { transfer: value };
      if (action === 'save') {
        assert.ok(['saved', 'canceled'].includes(value));
        if (value === 'saved') {
          const events = fs.readFileSync(path.join(worker.directory, 'native-events.jsonl'), 'utf8');
          assert.ok(events.includes('actual_export_store_readback_verified'), 'no saved acknowledgement before actual native verify');
          nativeSavedAcknowledged = true; reply = { saved: true, exportedCopy: true };
        } else reply = { canceled: true };
      }
      this.onmessage({ data: JSON.stringify({ nonce: message.nonce, request: message.request, result: reply }) });
    }).catch(error => {
      if (error.message !== 'destination_unverified') asynchronousFailures.push(error);
      this.onmessage({ data: JSON.stringify({ nonce: message.nonce, request: message.request, error: 'destination_unverified' }) });
    });
  } };
  const context = vm.createContext({ window, state, hasPy: false, Blob, TextEncoder, Uint8Array, atob, btoa, setTimeout, clearTimeout, Event,
    $: () => null, getEditContent: () => tab.content, getActiveTab: () => tab,
    saveEditOnce: () => assert.fail('original writer must not run'), commitDocumentSave: () => assert.fail('copy must not commit original'),
    saveAsSnapshot: () => assert.fail('mobile adapter must own Save As'), showToast: value => { toasts.push(value); },
    askChoice: async () => { tab.content = latestText; return 'zip'; },
    apiFetch: async (route, request) => {
      if (route === '/api/documents/history') {
        const body = JSON.parse(request.body);
        assert.equal(request.method, 'POST'); assert.equal(body.op, 'record');
        assert.ok(['checkpoint', 'draft'].includes(body.kind)); assert.equal(body.reason, 'native_export_copy');
        calls.push({ action: 'history', kind: body.kind });
        const recorded = fixture.history?.[historyIndex];
        if (recorded) assert.deepEqual(body, recorded.request, 'production recovery request equals actual Rust fixture request');
        // With history=[] the adapter is explicitly a filesystem fixture, never
        // presented as execution of the Rust history endpoint or review DB.
        fs.appendFileSync(journal, JSON.stringify(body) + '\n');
        const descriptor = fs.openSync(journal, 'r+'); try { fs.fsyncSync(descriptor); } finally { fs.closeSync(descriptor); }
        historyIndex++;
        if (recorded) return { ok: recorded.response.status >= 200 && recorded.response.status < 300,
          status: recorded.response.status, json: async () => copy(recorded.response.body) };
        return { ok: true, status: 200, json: async () => ({ ok: true, entry: { id: 'synthetic-history-' + historyIndex } }) };
      }
      assert.equal(route, fixture.request.path); assert.equal(request.method, fixture.request.method);
      const headers = headerMap(request.headers), semantic = key => key === 'content-type' || key.startsWith('x-readmd-copy-') || key.startsWith('x-readmd-bundle-');
      assert.deepEqual(Object.fromEntries(Object.entries(headers).filter(([key]) => semantic(key))),
        Object.fromEntries(Object.entries(requestHeaders).filter(([key]) => semantic(key))), 'production request matches real Rust headers including UUID/path');
      assert.deepEqual(Buffer.from(request.body), raw, 'production request matches real Rust raw UTF-8 body');
      calls.push({ action: 'bundle' });
      return { ok: fixture.response.status >= 200 && fixture.response.status < 300, status: fixture.response.status,
        json: async () => copy(result) };
    },
  });
  try {
    vm.runInContext(fs.readFileSync(path.join(repository, 'packages/mobile/android/web/export-bridge.js'), 'utf8') + '("bundle-contract-host-only");', context);
    handlers.get('message')({ data: 'readmd-export:bundle-contract-host-only', ports: [port] });
    vm.runInContext(fs.readFileSync(path.join(repository, 'assets/js/features/document-history.js'), 'utf8'), context);
    vm.runInContext(fs.readFileSync(path.join(repository, 'assets/js/editor/provider-save.js'), 'utf8'), context);
    const outcome = await context.saveAsSnapshot(snapshot, {});
    observedOutcome = outcome;
    if (asynchronousFailures.length) throw asynchronousFailures[0];
    assert.equal(outcome, worker.mode === 'saved', 'successful output requires native acknowledgement; failure/cancel must not claim success');
    assert.equal(outcome, nativeSavedAcknowledged);
    assert.deepEqual(calls, [{ action: 'history', kind: 'checkpoint' }, { action: 'history', kind: 'draft' }, { action: 'bundle' }]);
    assert.equal(tab.path, sourcePath); assert.equal(tab.content, latestText); assert.equal(tab.isDirty, true);
    assert.equal(tab.original, snapshot.original); assert.deepEqual(review, reviewBefore);
    assert.equal(tab._recoveryContent, latestText); assert.deepEqual(copy(tab._recoveryReview), watermark);
    // A separate filesystem read is the persistence check, not an in-memory stub.
    const cold = fs.readFileSync(journal, 'utf8').trimEnd().split('\n').map(line => JSON.parse(line));
    assert.equal(cold.length, 2); assert.equal(cold[0].content, text); assert.equal(cold[1].content, latestText);
    assert.deepEqual(cold[0].context.review, watermark); assert.deepEqual(cold[1].context.review, watermark);
    assert.equal(cold.some(entry => ['clear_draft', 'delete'].includes(entry.op)), false);
    const coldChild = spawnSync(process.execPath, ['--input-type=module', '-e',
      "import fs from 'node:fs';import{createHash}from'node:crypto';const sha=v=>createHash('sha256').update(v).digest('hex');const records=fs.readFileSync(process.argv[1],'utf8').trimEnd().split('\\n').map(JSON.parse);process.stdout.write(JSON.stringify(records.map(r=>({kind:r.kind,content_sha256:sha(r.content),review:r.context.review}))));", journal],
    { encoding: 'utf8', timeout: 10000 });
    assert.ifError(coldChild.error); assert.equal(coldChild.status, 0);
    const coldSummary = JSON.parse(coldChild.stdout);
    assert.deepEqual(coldSummary, cold.map(entry => ({ kind: entry.kind, content_sha256: hash(Buffer.from(entry.content)), review: entry.context.review })));
    fs.writeFileSync(path.join(directory, 'cold-fixture-journal-read.json'), JSON.stringify(coldSummary, null, 2) + '\n');
    const nativeTarget = path.join(worker.directory, 'selected-copy.zip');
    if (nativeSavedAcknowledged) {
      const readback = fs.readFileSync(nativeTarget); assert.deepEqual(readback, zip); assert.equal(hash(readback), result.sha256);
      assert.equal(fs.readFileSync(path.join(worker.directory, 'native-receipt.txt'), 'utf8'), `${zip.length}\t${result.sha256}\n`);
      assert.deepEqual([...storedArchive(readback)], [...candidate.entries]);
    }
    assert.ok(messages.some(message => message.action === 'save')); assert.ok(messages.filter(message => message.action === 'chunk').every(message => message.chunk_size <= 32768));
    return { outcome, nativeSavedAcknowledged, target_exists: fs.existsSync(nativeTarget),
      target_sha256: fs.existsSync(nativeTarget) ? hash(fs.readFileSync(nativeTarget)) : null,
      journal_sha256: hash(fs.readFileSync(journal)) };
  } catch (error) {
    scenarioFailure = { name: error.name, message: error.message }; throw error;
  } finally {
    fs.writeFileSync(path.join(directory, 'frontend-evidence.json'), JSON.stringify({ calls, messages, toasts, outcome: observedOutcome,
      source_path_unchanged: tab.path === sourcePath, draft_dirty: tab.isDirty, review_unchanged: JSON.stringify(review) === JSON.stringify(reviewBefore),
      rust_history_api_executed: false, production_history_js_executed: true, failure: scenarioFailure,
      journal_sha256: fs.existsSync(journal) ? hash(fs.readFileSync(journal)) : null }, null, 2) + '\n');
    handlers.get('pagehide')?.();
  }
}

async function main() {
  const parent = path.resolve(options['--work-parent'] || path.join(workspace, '.readmd-local'));
  assert.ok(parent.startsWith(workspace + path.sep) && parent.split(path.sep).includes('.readmd-local'), 'evidence parent must stay inside workspace .readmd-local');
  fs.mkdirSync(parent, { recursive: true });
  const work = fs.mkdtempSync(path.join(fs.realpathSync(parent), 'bundle-real-contract-'));
  fs.writeFileSync(path.join(work, '.owned-bundle-contract'), 'synthetic fixture and own compiler output only\n');
  const classes = path.join(work, 'classes'); fs.mkdirSync(classes);
  const report = { status: 'preparing', real_rust_response_replayed: false, production_javascript_executed: false,
    real_jvm_export_store_executed: false, android_saf_tested: false, ios_files_tested: false,
    network_used: false, cargo_run: false, device_started: false, model_loaded: false,
    rust_history_api_executed: false, draft_persistence_adapter: 'owned fsynced JSONL fixture, production document-history.js',
    source_sha256_before: Object.fromEntries(sourceNames.map(name => [name, hash(fs.readFileSync(path.join(repository, name)))])), scenarios: {} };
  let code = 1;
  try {
    const sourceDir = path.join(work, 'source'); fs.mkdirSync(sourceDir);
    for (const name of sourceNames) fs.copyFileSync(path.join(repository, name), path.join(sourceDir, path.basename(name)));
    const javaHome = options['--java-home'] || process.env.JAVA_HOME;
    const java = javaHome ? path.join(javaHome, 'bin/java') : 'java', javac = javaHome ? path.join(javaHome, 'bin/javac') : 'javac';
    const compiled = spawnSync(javac, ['-encoding', 'UTF-8', '-source', '8', '-target', '8', '-d', classes,
      path.join(repository, sourceNames[3]), path.join(repository, 'packages/mobile/android/test/BundleArtifactStoreHarness.java')],
    { encoding: 'utf8', timeout: 60000 });
    fs.writeFileSync(path.join(work, 'javac.log'), (compiled.stdout || '') + (compiled.stderr || ''));
    assert.ifError(compiled.error); assert.equal(compiled.status, 0, 'native storage test harness compiles');
    if (options['--prepare-only']) { report.status = 'prepared_not_executed'; code = 0; return; }
    assert.ok(options['--fixture'], '--fixture is required for real response execution');
    const originalFixture = fs.readFileSync(path.resolve(options['--fixture'])); report.fixture_sha256 = hash(originalFixture);
    fs.writeFileSync(path.join(work, 'fixture.json'), originalFixture);
    const candidate = normalizeFixture(JSON.parse(originalFixture));
    report.real_rust_response_replayed = true; report.rust_fixture_review_unchanged = !!(candidate.fixture.review?.before && candidate.fixture.review?.after);
    fs.writeFileSync(path.join(work, 'artifact.zip'), candidate.zip);
    fs.writeFileSync(path.join(work, 'source-disk.bin'), bytes64(candidate.fixture.source.bytes_base64));
    report.source_disk_sha256_before = hash(fs.readFileSync(path.join(work, 'source-disk.bin')));
    report.backend_source_sha256 = candidate.fixture.source_sha256;
    report.artifact_sha256 = hash(candidate.zip); report.artifact_size = candidate.zip.length;
    for (const mode of ['saved', 'cancel', 'corrupt', 'truncate', 'unreadable']) {
      const directory = path.join(work, mode); fs.mkdirSync(directory);
      const worker = await javaWorker(classes, path.join(directory, 'native'), mode, java);
      try {
        const result = await scenario(candidate, directory, worker);
        assert.equal(result.nativeSavedAcknowledged, mode === 'saved'); assert.equal(result.target_exists, mode !== 'cancel');
        report.scenarios[mode] = { status: 'passed', ...result };
      } finally { await worker.close(); }
    }
    report.production_javascript_executed = true; report.real_jvm_export_store_executed = true;
    report.source_disk_sha256_after = hash(fs.readFileSync(path.join(work, 'source-disk.bin')));
    assert.equal(report.source_disk_sha256_after, report.source_disk_sha256_before);
    assert.equal(hash(fs.readFileSync(path.resolve(options['--fixture']))), report.fixture_sha256, 'original Rust evidence remains unchanged');
    report.status = 'passed'; code = 0;
  } catch (error) {
    report.status = 'first_failure'; report.failure = { name: error.name, message: error.message, stack: error.stack };
    fs.writeFileSync(path.join(work, 'first-failure.txt'), error.stack + '\n');
  } finally {
    report.source_sha256_after = Object.fromEntries(sourceNames.map(name => [name, hash(fs.readFileSync(path.join(repository, name)))]));
    if (JSON.stringify(report.source_sha256_before) !== JSON.stringify(report.source_sha256_after)) {
      report.status = 'source_changed_during_test'; code = 1;
    }
    if (fs.existsSync(path.join(work, '.owned-bundle-contract')) && path.dirname(classes) === work) fs.rmSync(classes, { recursive: true, force: true });
    report.own_classes_removed = !fs.existsSync(classes);
    fs.writeFileSync(path.join(work, 'report.json'), JSON.stringify(report, null, 2) + '\n');
    process.stdout.write(JSON.stringify({ status: report.status, evidence: work, scenarios: Object.keys(report.scenarios), exit_code: code }) + '\n');
    process.exitCode = code;
  }
}
await main();
