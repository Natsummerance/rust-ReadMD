'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { randomUUID, webcrypto, createHash } = require('node:crypto');
const reviewSource = fs.readFileSync(path.join(__dirname, '../assets/js/editor/review.js'), 'utf8');
const exportSource = fs.readFileSync(path.join(__dirname, '../assets/js/features/export.js'), 'utf8');
const clone = value => JSON.parse(JSON.stringify(value));
function barrier() { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; }
const mobilePdfBytes = Buffer.from('%PDF-1.7\n%\xff\x80\n1 0 obj<</Type/Catalog>>endobj\n%%EOF\n', 'latin1');
const mobileHtmlBytes = Buffer.from('<!doctype html><html><body>中文</body></html>', 'utf8');
const mobileDocxMime = 'application/vnd.openxmlformats-officedocument.wordprocessingml.document';
const mobilePptxMime = 'application/vnd.openxmlformats-officedocument.presentationml.presentation';
// Minimal ZIP/OPC slide package for the frontend transport contract.
const mobilePptxBytes = Buffer.from('UEsDBBQAAAAIAAAAgl1Magnj0QAAAP0BAAATAAAAW0NvbnRlbnRfVHlwZXNdLnhtbK1RvU7DQAx+lejWqnHpwICaLsBKGXgB6+I0J+7HOrtVeXuctEiACixMlv39St68vDFJc0oxS+dGVb4DED9SQmkLUzZkKDWh2lr3wOhfcU+wXq1uwZeslHWpk4fbbh5owEPU5vFkZwkld65SFNfcn4lTVueQOQaPajgcc/8tZXlJaE05c2QMLAsjOLiaMCE/B1x0uyPVGnpqnrHqEyZjAbMCVxLTzdz2d6crVcswBE998YdkkvazWYpf1jZhyIs/yki0o5zHzX+3mV0/GsD89e07UEsDBBQAAAAIAAAAgl0vm14oigAAAPUAAAALAAAAX3JlbHMvLnJlbHONzz0OwjAMBeCrVDlAXRgYUJKJpSvqBaLU+RFNYiVGgtsTMRXEwOjnp8+yvOJmOJbcQqQ2PNKWmxKBmc4AzQZMpo2FMPeNKzUZ7mP1QMbejEc4TtMJ6t4QWu7NYV6VqPN6EMPyJPzHLs5Fi5di7wkz/zjx1eiyqR5ZCSIGqth6+G6PXRagJXx8qV9QSwMEFAAAAAgAAACCXU388AijAAAAEQEAABQAAABwcHQvcHJlc2VudGF0aW9uLnhtbI3PTQrCMBAF4KuEOYBpCy01NF25KbjzBCFJbSB/ZCJUT29qRQQ37uYx8z6YIbKYNGqfRTbBk9VZjyxyWHKOjFKUi3YCDyFqX3ZzSE7kEtOVfvecpU1VddQJ4+GNpH+QMM9G6lOQN1esHUnavlBcTEQYh8jQqkmdMX9mYhSHpu2AJLaNaVI10HGgP7eXB5Erh7qpjwWvgMg7h65v+y3sje9HxidQSwMEFAAAAAgAAACCXTZJoZWIAAAA6QAAAB8AAABwcHQvX3JlbHMvcHJlc2VudGF0aW9uLnhtbC5yZWxzjc89CgIxEAXgqyw5wM6uhYUkqWy2FS8QkskP5o9MBL29QSxWsLB88+AbHr9gVD2UTD5Umh4pZhLM915PAKQ9JkVzqZhHY0tLqo/YHFSlb8ohHJblCG1vMMn35rQZwdpmVjZdnxX/sYu1QeO56HvC3H+8AIrB4ABVc9gFe8fPdZ2HxkBy+FomX1BLAwQUAAAACAAAAIJd6U9p/t0AAADJAQAAFQAAAHBwdC9zbGlkZXMvc2xpZGUxLnhtbI1RSW7DMAz8iqEHlGkOPQi2Dz20tyCA8wE1Yh0DWghSSJO8vpZsdT/0MlyGMxSolrQ421y8C6KpU6eUSAPI8YTeyF0kDDP3GtmbNJc8AjEKhmTSFIN3sN1sHsCbKajVxPzHxLJ5m8L4Td+3pI+DszkKHRgxZ+H8zDTQngu9O++5mWyn7lUTjMdOKViJdQwWUUngh3z8MiK0DP623lbrx2ivH/Z/elexVDJdsqhvjX6ZY2ka7SQN6eqwFJSBM6T+ieMNQyNusthC7mTkglRWVD9YHgyfl4F6LCg/2L8DUEsBAhQDFAAAAAgAAACCXUxqCePRAAAA/QEAABMAAAAAAAAAAAAAAIABAAAAAFtDb250ZW50X1R5cGVzXS54bWxQSwECFAMUAAAACAAAAIJdL5teKIoAAAD1AAAACwAAAAAAAAAAAAAAgAECAQAAX3JlbHMvLnJlbHNQSwECFAMUAAAACAAAAIJdTfzwCKMAAAARAQAAFAAAAAAAAAAAAAAAgAG1AQAAcHB0L3ByZXNlbnRhdGlvbi54bWxQSwECFAMUAAAACAAAAIJdNkmhlYgAAADpAAAAHwAAAAAAAAAAAAAAgAGKAgAAcHB0L19yZWxzL3ByZXNlbnRhdGlvbi54bWwucmVsc1BLAQIUAxQAAAAIAAAAgl3pT2n+3QAAAMkBAAAVAAAAAAAAAAAAAACAAU8DAABwcHQvc2xpZGVzL3NsaWRlMS54bWxQSwUGAAAAAAUABQBMAQAAXwQAAAAA', 'base64');
// Standard ZIP/OPC fixture; a QA override exercises real kernel writer bytes.
const mobileDocxBytes = process.env.READMD_DOCX_ARTIFACT_QA_FILE ? fs.readFileSync(process.env.READMD_DOCX_ARTIFACT_QA_FILE) : Buffer.from('UEsDBBQAAAAIAKWdgl10JJxTuwAAAD4BAAATAAAAW0NvbnRlbnRfVHlwZXNdLnhtbJWQuQ7CMAyGX6XKiqgRAwNquwArMPACVuq2EbkUuxxvT8o1sDHa//FZrk73SFzcnPVcq0EkrgFYD+SQyxDJZ6ULyaHkMfUQUZ+xJ1guFivQwQt5mcvUoZpqSx2OVordLa/ZBF+rRJZVsXkZJ1atMEZrNErW4eLbH8r8TShz8unhwUSeZYOCpjpcKCXTUnHEJHt0uQ6uIbXQBj26jCgn41+80HVG0zc/tcUUNDEb3ztbfhWHxn/ugOfbmgdQSwMEFAAAAAgApZ2CXWF7L0OJAAAA8gAAAAsAAABfcmVscy8ucmVsc43POw4CIRAG4KsQDrCzWlgYoLLZ1ngBAsMjLo8MGPX2UlisxsJy5p98f0accdU9ltxCrI090pqb5KH3egRoJmDSbSoV80hcoaT7GMlD1eaqPcJ+ng9AW4MrsTXZYiWnxe44uzwr/mMX56LBUzG3hLn/qPi6GLImj13yeyEL9r2eBstBCfh4Ub0AUEsDBBQAAAAIAKWdgl2wolrnewAAAJ0AAAARAAAAd29yZC9kb2N1bWVudC54bWxFzjEOwjAMBdCrVD0ArhgYopAFxMrKGhLTVqrtyAkKcHqaMrC8L9v6km01UcKTkEv3ooWzqcd+KiUZgBwmJJ93kpDX20OUfFlHHaGKxqQSMOeZR1pgPwwHID9z72w1d4nvlqmhjeIuKh/k7nw93Sy0RVM30+avBP+H3BdQSwECFAMUAAAACAClnYJddCScU7sAAAA+AQAAEwAAAAAAAAAAAAAAgAEAAAAAW0NvbnRlbnRfVHlwZXNdLnhtbFBLAQIUAxQAAAAIAKWdgl1hey9DiQAAAPIAAAALAAAAAAAAAAAAAACAAewAAABfcmVscy8ucmVsc1BLAQIUAxQAAAAIAKWdgl2wolrnewAAAJ0AAAARAAAAAAAAAAAAAACAAZ4BAAB3b3JkL2RvY3VtZW50LnhtbFBLBQYAAAAAAwADALkAAABIAgAAAAA=', 'base64');
// A standard-library ZIP fixture (stored OCF mimetype, deflated XML/XHTML).
// An optional QA path exercises production JS with the real kernel writer
// artifact; Rust and zipfile verify the full ZIP/OPF/chapters/images.
const mobileEpubBytes = process.env.READMD_EPUB_ARTIFACT_QA_FILE ? fs.readFileSync(process.env.READMD_EPUB_ARTIFACT_QA_FILE) : Buffer.from('UEsDBBQAAAAAAAAAIQBvYassFAAAABQAAAAIAAAAbWltZXR5cGVhcHBsaWNhdGlvbi9lcHViK3ppcFBLAwQUAAAACAAAACEAF5UMaYYAAAC6AAAAFgAAAE1FVEEtSU5GL2NvbnRhaW5lci54bWxNzbEOwjAMBNBfibKikj1qMiAxg8QXmNSFiMS2GleCvycwFLYb7t2NiUkhEy7mWQu1YNeFPEPLzRNUbF6TZ0GaOK0VSf235jdm47gw65wLtl8081rKIKD3YE/Hw/niPqDzPctsTcUpw6AvwWBBpOQEmpkc41VaZ+kBN9z1J+vi6P723fYb31BLAwQUAAAACAAAACEAgmGpYI0AAADHAAAAEQAAAE9FQlBTL2NvbnRlbnQub3BmRc5BCsMgEAXQq8hsSzW0i0JR72LjmAyNOkRpkttXktDuBv7n/dHs+rcbUKxxSsXAWCs/lVqWRZLnIPM8qFvXPVTmAOKDc6GcDNxlB1ZHlyhgqVZTxSjIG3hlv4EYZwzHLdexxglERE/uWjdGA455ot7VJqk9vrRxUFarP1iYEh5usxr9E/fiGavze/sFUEsDBBQAAAAIAAAAIQBWk/qiXgAAAHUAAAAQAAAAT0VCUFMvYm9keS54aHRtbLPJKMnNUajIzckrtlXKKCkpsNLXLy8v1ys31ssvStc3tLS01K8AqVGys8lITUyxsynJLMlJtXMryq9KzbPRh/Bs9CFySfkplUB1hlBpBdeAUCegnCFQAURKH2SUHQBQSwECFAMUAAAAAAAAACEAb2GrLBQAAAAUAAAACAAAAAAAAAAAAAAAgAEAAAAAbWltZXR5cGVQSwECFAMUAAAACAAAACEAF5UMaYYAAAC6AAAAFgAAAAAAAAAAAAAAgAE6AAAATUVUQS1JTkYvY29udGFpbmVyLnhtbFBLAQIUAxQAAAAIAAAAIQCCYalgjQAAAMcAAAARAAAAAAAAAAAAAACAAfQAAABPRUJQUy9jb250ZW50Lm9wZlBLAQIUAxQAAAAIAAAAIQBWk/qiXgAAAHUAAAAQAAAAAAAAAAAAAACAAbABAABPRUJQUy9ib2R5LnhodG1sUEsFBgAAAAAEAAQA9wAAADwCAAAAAA==', 'base64');

// Protocol double: verifies the adapter's ordering/consent and editor scope.
// Filesystem freezing, output verification and SQLite atomicity have Rust tests.
async function fixture(settings = {}) {
  const calls = [], choices = [], toasts = [], nodes = new Map(), frozen = new Map(); let committedReceipt = null;
  const installed = new Set(settings.installedCapabilities || []), required = settings.requiredCapabilities || [];
  const snapshot = { document_id: 'document-a', path: 'A.md', generation: 1, review_revision: 1, revision: 'rev-1', content: 'AI A / AI B', changes: [
    { id: 'A', from: 0, to: 4, original: 'A', replacement: 'AI A', decision: 'pending', application: 'applied', version: 1 },
    { id: 'B', from: 7, to: 11, original: 'B', replacement: 'AI B', decision: 'pending', application: 'applied', version: 1 },
  ] };
  if (settings.noPending) snapshot.changes.forEach(change => { change.decision = 'accepted'; });
  if (settings.cjk) { snapshot.content = '中文 ' + snapshot.content; snapshot.changes.forEach(change => { change.from += 3; change.to += 3; }); }
  if (settings.oversized) { snapshot.content = 'a'.repeat(4 * 1024 * 1024 + 1); snapshot.changes = []; }
  const tab = { id: 'tab-a', path: 'A.md', name: 'A.md', original: snapshot.content, content: snapshot.content, isDirty: false, editGeneration: 0 };
  const state = { tabs: [tab], activeTabId: tab.id, editing: true, mode: 'file', file: tab.path, dir: '', original: tab.original,
    export: { fmt: settings.format || 'html', options: clone(settings.options || {}), defaults: {} } };
  function node() { return { value: '', textContent: '', className: '', title: '', dataset: {}, hidden: false, setAttribute() {}, addEventListener() {}, appendChild() {}, querySelector: () => null,
    classList: { add() {}, remove() {}, toggle() {}, contains: () => false } }; }
  for (const name of ['edit-area', 'export-result', 'export-open', 'export-reveal', 'export-opts', 'export-modal', 'exp-preset']) nodes.set(name, node());
  nodes.get('edit-area').value = snapshot.content;
  const listeners = new Map();
  const document = { getElementById: name => nodes.get(name) || null, querySelectorAll: () => [], createElement: node, addEventListener() {} };
  const window = { READMD_ENGINE: 'rust', READMD_MOBILE: settings.mobile === true, crypto: { randomUUID, subtle: webcrypto.subtle }, i18n: { t: (key, params) => key + (params ? JSON.stringify(params) : '') },
    addEventListener(type, fn) { if (!listeners.has(type)) listeners.set(type, []); listeners.get(type).push(fn); },
    dispatchEvent(event) { for (const listener of listeners.get(event.type) || []) listener(event); } };
  if (settings.holdDigest || settings.digestFailure) window.crypto.subtle = { async digest(algorithm, bytes) {
    calls.push({ url: 'artifact-digest', body: { algorithm, size: bytes.byteLength } });
    if (settings.holdDigest) { settings.holdDigest.entered.resolve(); await settings.holdDigest.release.promise; }
    if (settings.digestFailure) throw Error('secret digest failure');
    return webcrypto.subtle.digest(algorithm, bytes);
  } };
  if (settings.mobile) {
    window.ReadMDRecovery = { flush: async () => { calls.push({ url: 'recovery', body: {} }); return !settings.recoveryFailure; } };
    if (!settings.nativeMissing) window.ReadMDNativeSaveDocument = async (blob, name) => {
      calls.push({ url: 'mobile-save', body: { name, type: blob.type, size: blob.size, bytes: Buffer.from(await blob.arrayBuffer()).toString('base64') } });
      if (settings.holdMobileSave) { settings.holdMobileSave.entered.resolve(); await settings.holdMobileSave.release.promise; }
      if (settings.nativeFailure) throw Error('secret provider write/readback failed');
      return 'nativeOutcome' in settings ? settings.nativeOutcome : { saved: true, exportedCopy: true };
    };
  }
  const response = (data, ok = true) => ({ ok, status: ok ? 200 : 409, json: async () => clone(data) });
  async function fetch(url, opts) {
    const body = JSON.parse(opts.body); calls.push({ url, body: clone(body) });
    if (url === '/api/export/preview') {
      assert.ok(frozen.has(body.snapshot_id));
      assert.equal(frozen.get(body.snapshot_id).runtime_ready, true);
      if (settings.mobile) return response({ ok: false, error_code: 'pdf_engine_unavailable' }, false);
      return response({ ok: true, format: 'epub', warnings: [] });
    }
    if (url === '/api/review') {
      if (body.action === 'resume') return settings.denyResume ? { ok: false, status: 403, json: async () => ({ ok: false, error_code: 'review_not_authorized' }) } : response({ ok: true, found: Boolean(settings.resumeFound) });
      if (body.action === 'open' || body.action === 'read') return response(snapshot);
      assert.equal(body.document_id, snapshot.document_id);
      if (settings.holdEdit && body.action === 'edit') { settings.holdEdit.entered.resolve(); await settings.holdEdit.release.promise; settings.holdEdit = null; }
      if (body.generation !== snapshot.generation || body.review_revision !== snapshot.review_revision) return response({ ok: false, error_code: 'review_stale_generation' }, false);
      if (body.action === 'edit' || body.action === 'propose') {
        const before = snapshot.content;
        for (const edit of [...body.edits].reverse()) snapshot.content = snapshot.content.slice(0, edit.from) + edit.insert + snapshot.content.slice(edit.to);
        if (body.action === 'propose') for (const edit of body.edits) snapshot.changes.push({ id: 'C', from: edit.from, to: edit.from + edit.insert.length,
          original: before.slice(edit.from, edit.to), replacement: edit.insert, decision: 'pending', application: 'applied', version: 1 });
        snapshot.generation++; snapshot.review_revision++; snapshot.revision = 'rev-' + snapshot.generation;
        return response(snapshot);
      }
      throw new Error('Unexpected review action: ' + body.action);
    }
    assert.equal(url, '/api/export/snapshot');
    if (body.action === 'prepare') {
      if (settings.holdPrepare?.format === body.format) {
        const gate = settings.holdPrepare; gate.entered.resolve(); await gate.release.promise;
        if (settings.holdPrepare === gate) settings.holdPrepare = null;
      }
      assert.equal(body.doc_id, snapshot.document_id); assert.equal(body.generation, snapshot.generation); assert.equal(body.review_revision, snapshot.review_revision);
      const pending = snapshot.changes.filter(item => item.decision === 'pending');
      const prepared = { ok: true, snapshot_id: 'snapshot-' + (frozen.size + 1), format: body.format, pending_count: pending.length, pending_ids: pending.map(item => item.id),
        runtime_ready: required.every(id => installed.has(id)), retained_bytes: 1024,
        content: snapshot.content, options: body.options, versions: pending.map(item => [item.id, item.version]) };
      frozen.set(prepared.snapshot_id, clone(prepared));
      return response(prepared);
    }
    if (body.action === 'runtime') {
      const prepared = frozen.get(body.snapshot_id); assert.ok(prepared);
      const missing = [...required, ...(prepared.figures_require_fonts ? ['fonts'] : [])].find(id => !installed.has(id));
      if (missing) return response({ ok: false, error_code: { typst: 'typst_engine_unavailable', latex: 'latex_engine_unavailable', fonts: 'publication_fonts_unavailable' }[missing] }, false);
      prepared.runtime_ready = true; return response({ ok: true, snapshot_id: body.snapshot_id, runtime_ready: true });
    }
    if (body.action === 'discard') return response({ ok: true });
    if (body.action === 'artifact') {
      const prepared = frozen.get(body.snapshot_id); assert.ok(prepared);
      if (settings.holdPdfArtifact) { settings.holdPdfArtifact.entered.resolve(); await settings.holdPdfArtifact.release.promise; }
      if (settings.artifactFailure) return response({ ok: false, error_code: settings.artifactFailure }, false);
      const pdf = prepared.format === 'pdf', epub = prepared.format === 'epub', docx = prepared.format === 'docx', pptx = prepared.format === 'pptx';
      const bytes = pptx ? mobilePptxBytes : docx ? (settings.docxBytes || mobileDocxBytes) : epub ? (settings.epubBytes || mobileEpubBytes) : pdf ? mobilePdfBytes : mobileHtmlBytes;
      return response({ ok: true, format: pptx ? 'pptx' : docx ? 'docx' : epub ? 'epub' : pdf ? 'pdf' : 'html', mime: pptx ? mobilePptxMime : docx ? mobileDocxMime : epub ? 'application/epub+zip' : pdf ? 'application/pdf' : 'text/html;charset=utf-8', encoding: 'base64',
        bytes_base64: bytes.toString('base64'), sha256: createHash('sha256').update(bytes).digest('hex'),
        size: bytes.length, snapshot_id: body.snapshot_id, exported_copy: true, artifact_only: true,
        ...(pptx ? { mode: 'artifact' } : docx ? { mode: 'artifact', ...settings.docxArtifact } : epub ? { mode: 'artifact', ...settings.epubArtifact } : pdf ? { mode: 'artifact', pages: 1, ...settings.pdfArtifact } : settings.htmlArtifact) });
    }
    if (body.action === 'figures') {
      const prepared = frozen.get(body.snapshot_id); assert.equal(prepared.runtime_ready, true);
      if (settings.figuresRequireFonts) { prepared.figures_require_fonts = true; prepared.runtime_ready = installed.has('fonts'); }
      return response({ ok: true, runtime_ready: prepared.runtime_ready, retained_bytes: 1024 });
    }
    if (body.action === 'reconcile') return response({ ok: true, state: committedReceipt ? 'committed' : 'commit_intent', receipt: committedReceipt });
    assert.equal(body.action, 'commit');
    if (settings.holdCommit) { settings.holdCommit.entered.resolve(); await settings.holdCommit.release.promise; }
    if (settings.failure) return response({ ok: false, error_code: settings.failure, error: 'secret provider URL or local traceback' }, false);
    if (settings.uncertainCommit) throw new TypeError('secret dropped network connection');
    const prepared = frozen.get(body.snapshot_id); assert.ok(prepared);
    assert.equal(prepared.runtime_ready, true);
    if (prepared.pending_count) assert.equal(body.accept_pending, true);
    for (const [changeId, version] of prepared.versions) {
      const change = snapshot.changes.find(item => item.id === changeId);
      if (change?.version === version && change.decision === 'pending') { change.decision = 'accepted'; change.version++; }
    }
    snapshot.review_revision++;
    committedReceipt = clone({ ok: true, path: 'out.' + state.export.fmt, size: prepared.content.length, warns: [], review: snapshot, review_conflicts: [], finalization_pending: false });
    if (settings.loseCommitAck) throw new TypeError('secret dropped network connection');
    return response(committedReceipt);
  }
  const context = vm.createContext({ window, document, state, TextEncoder, Uint32Array, Uint8Array, Blob, atob, AbortController, crypto: { randomUUID }, setTimeout, clearTimeout,
    CustomEvent: class { constructor(type, value) { this.type = type; Object.assign(this, value); } },
    $: name => nodes.get(name) || null, apiFetch: fetch, getActiveTab: () => state.tabs.find(item => item.id === state.activeTabId),
    getEditContent: () => nodes.get('edit-area').value, i18n: window.i18n, showToast: value => toasts.push(value), busy() {}, renderTabsBar() {}, updateUnloadGuard() {},
    warnMessages: () => [], apiMessage: (data, fallback) => data.error_code || fallback, hasPy: !settings.mobile,
    py: { export_doc(format, payload) {
      if (!settings.oversized) throw new Error('Legacy export bypass');
      calls.push({ url: 'native-legacy', body: { format, ...clone(payload) } }); return { ok: true, path: 'large.' + format, warns: [] };
    }, export_epub(content, _out, _meta, _options, _base, provenance) {
      if (!settings.oversized) throw new Error('Legacy EPUB bypass');
      calls.push({ url: 'native-legacy', body: { format: 'epub', content, ...clone(provenance) } }); return { ok: true, path: 'large.epub', warns: [] };
    } },
    askChoice: async (title, description, buttons) => { choices.push({ title, description, buttons }); return typeof settings.choice === 'function' ? settings.choice() : settings.choice || 'export'; },
    switchTab: async id => { state.activeTabId = id; }, toggleEdit: async () => { state.editing = true; },
  });
  vm.runInContext(reviewSource, context);
  vm.runInContext(exportSource, context);
  const actualPrepareFigures = context.prepareExportFigures;
  const figureInputs = [];
  context.prepareExportFigures = async (content, options) => {
    calls.push({ url: 'figures', body: { content } }); figureInputs.push(content);
    if (settings.holdFigures) { settings.holdFigures.entered.resolve(); await settings.holdFigures.release.promise; }
    return { ...options, figures: { rendered: [{ key: 'fixed-fence', svg: settings.figureSvg || '<svg/>' }] } };
  };
  context.renderExportWarns = () => {};
  window.ReadMDCapabilities = context.ReadMDCapabilities = {
    ensure: async id => {
      if (settings.trackCapabilities) calls.push({ url: 'capability', body: { id } });
      if (settings.denyCapability === id) return false;
      installed.add(id); return true;
    },
    ensurePublication: async (content, options) => {
      if (settings.trackCapabilities) calls.push({ url: 'publication', body: clone({ content, options }) });
      if (settings.holdPublication) { settings.holdPublication.entered.resolve(); await settings.holdPublication.release.promise; }
      if (options.pdf?.engine && !['rust', 'typst'].includes(options.pdf.engine) || !/[\u2e80-\u9fff\uac00-\ud7af\uf900-\ufaff]/u.test(content + JSON.stringify(options))) return true;
      if (settings.denyCapability === 'fonts') return false;
      installed.add('fonts'); return true;
    },
  };
  if (!settings.oversized) { await window.ReadMDReview.ensure(tab); assert.equal(await window.ReadMDReview.flush(tab), true); }
  return { context, state, tab, snapshot, nodes, calls, choices, toasts, figureInputs, actualPrepareFigures, frozen, review: window.ReadMDReview,
    run: () => context.runExport(),
    type(text) { nodes.get('edit-area').value = text; tab.content = text; tab.editGeneration++; },
  };
}

for (const format of ['html', 'pdf', 'docx', 'epub', 'tex']) test(format + ': consent is bound to the prepared snapshot and Rust never uses the legacy bridge', async () => {
  const app = await fixture({ format });
  await app.run();
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['accepted', 'accepted']);
  assert.equal(app.choices.length, 1);
  assert.deepEqual(clone(app.choices[0].buttons.map(item => [item.id, item.label])), [
    ['export', 'export.acceptAllAndExport'], ['review', 'export.viewChanges'], ['cancel', 'dialog.cancel'],
  ]);
  const route = app.calls.filter(call => call.url === '/api/export/snapshot');
  assert.deepEqual(route.map(call => call.body.action), ['prepare', 'figures', 'commit']);
  assert.equal(route.at(-1).body.snapshot_id, 'snapshot-1');
});

for (const choice of ['cancel', 'review']) test(choice + ': opening review or cancelling exports changes no review decision', async () => {
  const app = await fixture({ choice }); await app.run();
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['pending', 'pending']);
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'discard']);
  assert.equal(app.figureInputs.length, 0);
});

for (const failure of ['cancelled', 'export_write_failed']) test(failure + ': an unsuccessful commit leaves every pending change intact and scrubs transport detail', async () => {
  const app = await fixture({ failure }); await app.run();
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['pending', 'pending']);
  assert.ok(!app.toasts.some(text => text.includes('secret')));
  assert.equal(app.calls.some(call => call.url === '/api/export/snapshot' && call.body.action === 'discard'), false, 'a commit intent is never discarded');
});

test('preparation freezes before figure work; double activation creates one export; later C stays pending', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = await fixture({ holdFigures: gate });
  const first = app.run(), second = app.run(); assert.equal(first, second);
  await gate.entered.promise;
  const stamp = await app.review.capture(app.tab);
  await app.review.propose([{ from: stamp.content.length, to: stamp.content.length, insert: ' / AI C' }], stamp, app.tab);
  gate.release.resolve(); await first;
  assert.equal(app.figureInputs[0], 'AI A / AI B');
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['accepted', 'accepted', 'pending']);
  assert.equal(app.snapshot.content, 'AI A / AI B / AI C');
  assert.ok(app.calls.findIndex(call => call.body.action === 'prepare') < app.calls.findIndex(call => call.url === 'figures'));
  assert.equal(app.calls.filter(call => call.body.action === 'commit').length, 1);
});

test('a delayed export receipt reads the current head and keeps newer typing and another active document', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = await fixture({ holdCommit: gate });
  const exported = app.run(); await gate.entered.promise;
  app.type('AI A / AI B + hand input'); assert.equal(await app.review.flush(app.tab), true);
  const other = { id: 'tab-other', path: 'Other.md', content: 'Other typed text', original: 'Other typed text' };
  app.state.tabs.push(other); app.state.activeTabId = other.id; app.nodes.get('edit-area').value = other.content;
  gate.release.resolve(); await exported;
  assert.equal(app.tab.content, 'AI A / AI B + hand input');
  assert.equal(other.content, 'Other typed text'); assert.equal(app.nodes.get('edit-area').value, 'Other typed text');
});

test('an external AI head rebases a definitively stale queued edit instead of erasing hand input', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = await fixture({ holdEdit: gate });
  app.type('AI A / AI B + hand'); const flushing = app.review.flush(app.tab); await gate.entered.promise;
  app.snapshot.content = 'NEW A / AI B'; app.snapshot.generation++; app.snapshot.review_revision++;
  app.snapshot.changes[0].replacement = 'NEW A'; app.snapshot.changes[0].to = 5;
  const adopted = app.review.adopt(clone(app.snapshot), app.tab);
  gate.release.resolve(); await flushing; assert.equal(await adopted, true);
  assert.equal(await app.review.flush(app.tab), true);
  assert.equal(app.snapshot.content, 'NEW A / AI B + hand');
  assert.equal(app.nodes.get('edit-area').value, 'NEW A / AI B + hand');
  const edits = app.calls.filter(call => call.body.action === 'edit');
  assert.equal(edits.length, 2); assert.equal(edits[1].body.generation, 2);
  assert.notEqual(edits[0].body.call_id, edits[1].body.call_id);
});

test('presentation snapshot requires explicit consent before committing or accepting pending changes', async () => {
  const app = await fixture({ format: 'presentation', choice: 'review' }); await app.run();
  assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 1);
  assert.equal(app.calls.some(call => call.body.action === 'commit' || call.url === '/api/export'), false);
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['pending', 'pending']);
});

test('returning to a format reuses only its exact prepared document generation and closing releases all previews', async () => {
  const app = await fixture();
  const prepare = fmt => app.context.prepareReviewExport(fmt, {}, 'A', app.tab, true);
  const first = await prepare('pdf');
  const second = await prepare('docx');
  const again = await prepare('pdf');
  assert.equal(again, first);
  assert.notEqual(second.snapshot_id, first.snapshot_id);
  assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 2);
  assert.equal(app.calls.filter(call => call.body.action === 'discard').length, 0);
  app.type('A different visible body.');
  const changed = await prepare('pdf');
  assert.notEqual(changed.snapshot_id, first.snapshot_id);
  assert.notEqual(changed.stamp.generation, first.stamp.generation);
  await app.context.discardPreparedExports();
  assert.equal(new Set(app.calls.filter(call => call.body.action === 'discard').map(call => call.body.snapshot_id)).size, 3);
  assert.ok(app.snapshot.changes.every(change => change.decision !== 'accepted'));
});

test('large preview inputs are released instead of accumulating and never accept review changes', async () => {
  const app = await fixture();
  const first = await app.context.prepareReviewExport('pdf', {}, 'A', app.tab, true);
  first.retained_bytes = 16 * 1024 * 1024 + 1;
  await app.context.prepareReviewExport('docx', {}, 'A', app.tab, true);
  assert.equal(first.phase, 'discarded');
  assert.equal(app.calls.filter(call => call.body.action === 'discard' && call.body.snapshot_id === first.snapshot_id).length, 1);
  assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['pending', 'pending']);
});

test('a ready snapshot needs no duplicate runtime bind while missing runtime still requires a real acknowledgement', async () => {
  const ready = await fixture();
  const frozen = await ready.context.prepareReviewExport('pdf', {}, 'A', ready.tab, true);
  await ready.context.bindSnapshotRuntime(frozen); await ready.context.bindSnapshotRuntime(frozen);
  assert.equal(ready.calls.filter(call => call.body.action === 'runtime').length, 0);
  const missing = await fixture({requiredCapabilities:['fonts']});
  const waiting = await missing.context.prepareReviewExport('pdf', {}, 'A', missing.tab, true);
  await assert.rejects(() => missing.context.bindSnapshotRuntime(waiting));
  assert.equal(missing.calls.filter(call => call.body.action === 'runtime').length, 1);
  assert.equal(waiting.runtime_ready, false);
});

test('a late preparation from an abandoned format cannot replace the current preview snapshot', async () => {
  const gate = { entered: barrier(), release: barrier(), format: 'pdf' };
  const app = await fixture({ holdPrepare: gate });
  const older = app.context.prepareReviewExport('pdf', {}, 'A', app.tab, true);
  await gate.entered.promise;
  const current = await app.context.prepareReviewExport('docx', {}, 'A', app.tab, true);
  gate.release.resolve();
  const old = await older;
  const stillCurrent = await app.context.prepareReviewExport('docx', {}, 'A', app.tab, true);
  assert.equal(stillCurrent, current);
  assert.notEqual(old.snapshot_id, current.snapshot_id);
  assert.equal(current.phase, 'prepared');
  assert.equal(app.calls.filter(call => call.body.action === 'discard' && call.body.snapshot_id === current.snapshot_id).length, 0);
  assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['pending', 'pending']);
});

test('native preview and the final export reuse the same frozen snapshot and bind figures once', async () => {
  const app = await fixture({ format: 'epub' }); let generatePreview;
  app.context.setTimeout = callback => { generatePreview = callback; return 1; };
  app.context.renderNativeExportPreview = () => {};
  const modal = { classList: { contains: () => true, remove() {} } }; app.nodes.set('export-preview-modal', modal);
  const options = app.context.collectExportOptions();
  app.context.requestNativeExportPreview('epub', options, app.snapshot.content, 'A', '');
  await generatePreview(); await app.run();
  const preview = app.calls.find(call => call.url === '/api/export/preview');
  const commit = app.calls.find(call => call.body.action === 'commit');
  assert.ok(preview); assert.equal(preview.body.snapshot_id, commit.body.snapshot_id);
  assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 1);
  assert.equal(app.calls.filter(call => call.body.action === 'figures').length, 1);
});

test('native preview distinguishes same-name sources and review heads while reusing identical inputs', async () => {
  const app = await fixture();
  const first = app.tab;
  const second = { ...first, id: 'tab-other', path: 'Other/A.md' };
  app.state.tabs.push(second);
  const heads = new Map([[first, app.snapshot], [second, { ...app.snapshot, document_id: 'document-b' }]]);
  app.review.snapshot = tab => heads.get(tab);
  app.nodes.set('export-preview-modal', { classList: { contains: () => true, remove() {} } });
  let pending;
  app.context.setTimeout = fn => { pending = fn; return 1; };
  app.context.clearTimeout = () => { pending = null; };
  const prepared = [], rendered = [];
  app.context.prepareReviewExport = async (format, options, _name, tab) => {
    const stamp = heads.get(tab);
    const label = [tab.path, stamp.document_id, stamp.review_revision, format, options.table.style].join('/');
    prepared.push(label);
    return { stamp, previewData: { label }, previewDataAt: Date.now() };
  };
  app.context.renderNativeExportPreview = preset => {
    rendered.push([vm.runInContext('nativeExportPreview.data.label', app.context), preset]);
  };
  async function preview(format, style, preset = 'Default') {
    app.context.requestNativeExportPreview(format, { table: { style } }, app.snapshot.content, 'A', preset);
    const run = pending;
    pending = null;
    if (run) await run();
  }

  await preview('pptx', 'grid');
  await preview('pptx', 'grid', 'Same settings');
  app.state.activeTabId = second.id;
  await preview('pptx', 'grid');
  heads.get(second).review_revision++;
  await preview('pptx', 'grid');
  await preview('pptx', 'three-line');
  await preview('docx', 'three-line');
  assert.deepEqual(prepared, [
    'A.md/document-a/1/pptx/grid',
    'Other/A.md/document-b/1/pptx/grid',
    'Other/A.md/document-b/2/pptx/grid',
    'Other/A.md/document-b/2/pptx/three-line',
    'Other/A.md/document-b/2/docx/three-line',
  ]);
  assert.deepEqual(rendered, [
    [prepared[0], 'Default'], [prepared[0], 'Same settings'],
    ...prepared.slice(1).map(label => [label, 'Default']),
  ]);
});

test('a lost commit acknowledgement reconciles its durable receipt without invoking another export', async () => {
  const app = await fixture({ loseCommitAck: true }); await app.run();
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'figures', 'commit', 'reconcile']);
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['accepted', 'accepted']);
  assert.equal(app.nodes.get('export-result').className, 'export-result ok');
});

test('an unresolved commit intent never reports export success or discards the prepared consent', async () => {
  const app = await fixture({ uncertainCommit: true }); await app.run();
  assert.deepEqual(app.snapshot.changes.map(item => item.decision), ['pending', 'pending']);
  assert.equal(app.nodes.get('export-result').className, 'export-result err');
  assert.equal(app.calls.some(call => call.body.action === 'discard'), false);
  assert.ok(!app.toasts.some(text => text.includes('secret')));
});

for (const format of ['html', 'epub']) test('oversized untracked ' + format + ' uses legacy export only after a read confirms no review exists', async () => {
  const app = await fixture({ oversized: true, format }); await app.run();
  const resume = app.calls.find(call => call.body.action === 'resume'), exported = app.calls.find(call => call.url === 'native-legacy');
  assert.ok(resume); assert.equal(resume.body.path, 'A.md'); assert.ok(exported); assert.equal(exported.body.source_path, 'A.md');
  assert.equal(exported.body.source_identity.tab_id, app.tab.id);
  assert.equal(app.calls.some(call => call.body.action === 'open' || call.body.action === 'prepare'), false, 'no review or snapshot database creation');
});

for (const mode of ['denyResume', 'resumeFound']) test('oversized source cannot bypass review protection when ' + mode, async () => {
  const app = await fixture({ oversized: true, [mode]: true }); await app.run();
  assert.equal(app.calls.some(call => call.url === 'native-legacy'), false);
  assert.equal(app.calls.some(call => call.body.action === 'open' || call.body.action === 'prepare'), false);
});

for (const engine of ['plantuml', 'puml']) test(engine + ' is rendered to a frozen SVG before commit without enabling remote rendering', async () => {
  const app = await fixture(), requests = [], svg = '<svg xmlns="http://www.w3.org/2000/svg"><text>A</text></svg>';
  app.context.apiFetch = async (_url, options) => {
    const body = JSON.parse(options.body); requests.push(body);
    return { ok: true, json: async () => body.action === 'fences' ? { ok: true, fences: [{ engine, key: 'plant-' + engine, code: 'A -> B' }] } : { ok: true, svg } };
  };
  const svgNode = { setAttribute() {}, querySelectorAll: () => [] };
  app.context.document.createElement = () => ({ style: {}, remove() {}, querySelector: name => name === 'svg' ? svgNode : null });
  app.context.document.body = { append() {} };
  app.context.Element = class {};
  app.context.XMLSerializer = class { serializeToString() { return svg; } };
  app.context.diagramOutputMarkup = value => value;
  app.context.renderLocalDiagram = () => { throw new Error('PlantUML must use the local API renderer'); };
  const options = await app.actualPrepareFigures('```' + engine + '\nA -> B\n```', {});
  assert.equal(requests[1].action, 'render'); assert.equal(requests[1].engine, engine); assert.equal(requests[1].allow_remote, false);
  assert.deepEqual(clone(options.figures.rendered), [{ key: 'plant-' + engine, svg }]);
});

test('missing PDF engine and fonts install after prepare, then bind before figures without refreshing source or accepting newer C', async () => {
  const gate = { entered: barrier(), release: barrier() };
  const app = await fixture({ format: 'pdf', cjk: true, options: { pdf: { engine: 'typst' } }, requiredCapabilities: ['typst', 'fonts'], trackCapabilities: true, holdPublication: gate });
  const exporting = app.run(); await gate.entered.promise;
  const prepared = [...app.frozen.values()][0]; assert.equal(prepared.runtime_ready, false); assert.equal(prepared.content, '中文 AI A / AI B');
  assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['pending', 'pending']);
  const stamp = await app.review.capture(app.tab);
  await app.review.propose([{ from: stamp.content.length, to: stamp.content.length, insert: ' / AI C' }], stamp, app.tab);
  gate.release.resolve(); await exporting;
  const order = app.calls.filter(call => call.url !== '/api/review').map(call => call.url === 'capability' ? 'ensure:' + call.body.id : call.url === 'publication' ? 'ensure:publication' : call.url === 'figures' ? 'render:figures' : call.body.action);
  assert.deepEqual(order, ['prepare', 'ensure:typst', 'ensure:publication', 'runtime', 'render:figures', 'figures', 'ensure:publication', 'commit']);
  assert.equal(app.figureInputs[0], '中文 AI A / AI B');
  assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['accepted', 'accepted', 'pending']);
  assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 1);
  assert.equal(app.calls.find(call => call.body.action === 'runtime').body.snapshot_id, prepared.snapshot_id);
});

test('DOCX publication fonts use the frozen projection-safe PDF engine instead of inherited TeX settings', async () => {
  const app = await fixture({ format: 'docx', cjk: true, options: { pdf: { engine: 'xelatex' } }, requiredCapabilities: ['fonts'], trackCapabilities: true });
  await app.run();
  const publication = app.calls.find(call => call.url === 'publication'); assert.ok(publication);
  assert.equal(publication.body.options.pdf.engine, 'rust'); assert.equal(app.state.export.options.pdf.engine, 'xelatex');
  assert.equal(app.calls.some(call => call.url === 'capability'), false, 'irrelevant TeX settings do not install a TeX engine for DOCX');
  const order = app.calls.filter(call => call.url !== '/api/review').map(call => call.url === 'publication' ? 'ensure:publication' : call.url === 'figures' ? 'render:figures' : call.body.action);
  assert.deepEqual(order, ['prepare', 'ensure:publication', 'runtime', 'render:figures', 'figures', 'ensure:publication', 'commit']);
});

for (const denied of ['typst', 'fonts']) test('declining required ' + denied + ' installation discards only the prepared snapshot and preserves review decisions', async () => {
  const app = await fixture({ format: 'pdf', cjk: true, options: { pdf: { engine: 'typst' } }, requiredCapabilities: ['typst', 'fonts'], denyCapability: denied, trackCapabilities: true });
  await app.run();
  assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['pending', 'pending']);
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'discard']);
  assert.equal(app.figureInputs.length, 0);
});

for (const entry of [
  { format: 'pdf', engine: 'typst', required: ['typst', 'fonts'], cjk: true },
  { format: 'pdf', engine: 'xelatex', required: ['latex'] },
  { format: 'docx', engine: 'pdflatex', required: ['fonts'], cjk: true },
]) test(entry.format + '/' + entry.engine + ' preview keeps the install card and reuses its frozen snapshot after missing runtime installation', async () => {
  const app = await fixture({ format: entry.format, cjk: entry.cjk, options: { pdf: { engine: entry.engine } }, requiredCapabilities: entry.required, trackCapabilities: true });
  let nextTurn;
  app.context.setTimeout = callback => { nextTurn = callback; return 1; }; app.context.clearTimeout = () => {};
  app.context.renderNativeExportPreview = () => {};
  app.context._t = app.context.window.i18n.t;
  const element = () => ({ children: [], classList: { add() {}, remove() {} }, remove() {}, setAttribute() {}, replaceChildren() { this.children = []; }, append(...children) { this.children.push(...children); } });
  const capability = element(); app.nodes.set('export-preview-capability', capability);
  app.nodes.set('export-preview-card', element());
  app.nodes.set('export-preview-modal', { classList: { contains: () => true, remove() {} }, querySelector: () => null });
  app.context.document.createElement = element;
  const options = app.context.collectExportOptions();
  app.context.updateExportLivePreview = () => app.context.requestNativeExportPreview(entry.format, options, app.snapshot.content, 'A', '');
  app.context.updateExportLivePreview(); await nextTurn();
  assert.equal(app.calls.some(call => ['capability', 'publication', 'figures'].includes(call.url)), false, 'opening a preview does not prompt for installation or begin rendering');
  for (const id of entry.required) {
    assert.equal(capability.children.length, 2, 'existing explanatory text and install button');
    const install = capability.children[1]; assert.equal(install.textContent, 'capability.installContinue');
    await install.onclick({ stopPropagation() {} });
    assert.equal(app.calls.filter(call => call.url === 'capability').at(-1).body.id, id);
    await nextTurn();
  }
  const preview = app.calls.find(call => call.url === '/api/export/preview'); assert.ok(preview);
  await app.run();
  assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 1);
  assert.equal(app.calls.filter(call => call.body.action === 'figures').length, 1);
  assert.equal(app.calls.find(call => call.body.action === 'commit').body.snapshot_id, preview.body.snapshot_id);
  assert.ok(app.calls.filter(call => call.body.action === 'runtime').every(call => call.body.snapshot_id === preview.body.snapshot_id));
});

test('CJK labels rendered from ASCII source bind newly required fonts for PDF and DOCX without refreshing the snapshot', async () => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg"><text>中文轴标</text></svg>';
  for (const format of ['pdf', 'docx']) {
    const gate = { entered: barrier(), release: barrier() };
    const app = await fixture({ format, options: { pdf: { engine: format === 'docx' ? 'xelatex' : 'rust' } }, figuresRequireFonts: true, figureSvg: svg, trackCapabilities: true, holdFigures: gate });
    const exporting = app.run(); await gate.entered.promise;
    const prepared = [...app.frozen.values()][0]; assert.equal(prepared.runtime_ready, true); assert.equal(prepared.content, 'AI A / AI B');
    const stamp = await app.review.capture(app.tab); await app.review.propose([{ from: stamp.content.length, to: stamp.content.length, insert: ' / AI C' }], stamp, app.tab);
    gate.release.resolve(); await exporting;
    const publications = app.calls.filter(call => call.url === 'publication'); assert.equal(publications.length, 2);
    assert.equal(publications[0].body.options.figures, undefined); assert.equal(publications[1].body.options.figures.rendered[0].svg, svg);
    assert.ok(publications.every(call => call.body.content === 'AI A / AI B' && call.body.options.pdf.engine === 'rust'));
    const order = app.calls.filter(call => call.url !== '/api/review').map(call => call.url === 'publication' ? 'publication' : call.url === 'figures' ? 'render' : call.body.action);
    assert.deepEqual(order, ['prepare', 'publication', 'render', 'figures', 'publication', 'runtime', 'commit']);
    assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['accepted', 'accepted', 'pending']);
    assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 1); assert.equal(app.calls.filter(call => call.body.action === 'figures').length, 1);
    assert.ok(app.calls.filter(call => ['runtime', 'commit'].includes(call.body.action)).every(call => call.body.snapshot_id === prepared.snapshot_id));
  }
});

test('CJK SVG labels discovered after preview rendering show the existing font install card and retain that snapshot and its rendered figures', async () => {
  const app = await fixture({ format: 'docx', options: { pdf: { engine: 'xelatex' } }, figuresRequireFonts: true, figureSvg: '<svg><text>中文轴标</text></svg>', trackCapabilities: true }); let nextTurn;
  app.context.setTimeout = callback => { nextTurn = callback; return 1; }; app.context.clearTimeout = () => {};
  app.context.renderNativeExportPreview = () => {}; app.context._t = app.context.window.i18n.t;
  const element = () => ({ children: [], classList: { add() {}, remove() {} }, remove() {}, setAttribute() {}, replaceChildren() { this.children = []; }, append(...children) { this.children.push(...children); } });
  const capability = element(); app.nodes.set('export-preview-capability', capability); app.nodes.set('export-preview-card', element());
  app.nodes.set('export-preview-modal', { classList: { contains: () => true, remove() {} }, querySelector: () => null }); app.context.document.createElement = element;
  const options = app.context.collectExportOptions(); app.context.updateExportLivePreview = () => app.context.requestNativeExportPreview('docx', options, app.snapshot.content, 'A', '');
  app.context.updateExportLivePreview(); await nextTurn();
  assert.equal(app.calls.some(call => ['capability', 'publication', '/api/export/preview'].includes(call.url)), false, 'preview does not prompt or publish with missing fonts');
  assert.equal(capability.children[0].textContent, 'error.publication_fonts_unavailable'); assert.equal(capability.children[1].textContent, 'capability.installContinue');
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'figures', 'runtime']);
  assert.deepEqual(app.snapshot.changes.map(change => change.decision), ['pending', 'pending']);
  await capability.children[1].onclick({ stopPropagation() {} }); await nextTurn();
  const preview = app.calls.find(call => call.url === '/api/export/preview'); assert.ok(preview); await app.run();
  assert.equal(app.calls.filter(call => call.body.action === 'prepare').length, 1); assert.equal(app.calls.filter(call => call.body.action === 'figures').length, 1); assert.equal(app.figureInputs.length, 1);
  assert.ok(app.calls.filter(call => ['runtime', 'commit'].includes(call.body.action)).every(call => call.body.snapshot_id === preview.body.snapshot_id));
  assert.equal(app.calls.find(call => call.url === 'capability').body.id, 'fonts');
});

function retainedMobileDraft(app) {
  return clone({ path: app.tab.path, original: app.tab.original, content: app.tab.content, isDirty: app.tab.isDirty,
    recoveryKey: app.tab.recoveryKey, recoveryContent: app.tab._recoveryContent });
}
function assertNoMobileReviewCommit(app) {
  assert.equal(app.calls.some(call => call.url === '/api/export' || call.url === 'native-legacy'
    || ['commit', 'reconcile', 'resolve'].includes(call.body.action)), false, 'a mobile copy never publishes a desktop output or accepts review changes');
}

for (const language of ['zh-CN', 'en', 'fr']) test('mobile formats without a system-save adapter stop before snapshot/consent with ' + language + ' fallback', async () => {
  const english = JSON.parse(fs.readFileSync(path.join(__dirname, '../assets/i18n/en.json'), 'utf8'));
  const dictionary = JSON.parse(fs.readFileSync(path.join(__dirname, '../assets/i18n', language + '.json'), 'utf8'));
  for (const format of ['tex', 'png', 'png-pages']) {
    const app = await fixture({ mobile: true, format });
    vm.runInContext(fs.readFileSync(path.join(__dirname, '../assets/js/core/i18n.js'), 'utf8'), app.context);
    app.context.i18n = app.context.window.i18n;
    app.context.i18n.dict = dictionary; app.context.i18n.fallbackDict = english;
    app.context.collectExportOptions = () => assert.fail('unsupported mobile export must stop before option collection');
    app.tab.isDirty = true; app.tab.recoveryKey = 'keep'; app.tab._recoveryContent = app.tab.content;
    const draft = retainedMobileDraft(app), review = clone(app.snapshot), calls = app.calls.length; await app.run();
    assert.equal(app.calls.length, calls, format + ' never freezes, renders, installs, asks a desktop chooser or commits');
    assert.equal(app.choices.length, 0); assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review);
    const message = dictionary['export.mobileFormatUnavailable'] || english['export.mobileFormatUnavailable'];
    assert.equal(app.toasts.at(-1), message); assert.equal(app.nodes.get('export-result').textContent, message);
    assert.equal(app.nodes.get('export-result').className, 'export-result err'); assertNoMobileReviewCommit(app);
  }
});

test('mobile EPUB exports a frozen OCF copy after durable recovery and keeps the source and review', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'epub' });
  app.tab.isDirty = true; app.tab.recoveryKey = 'epub-draft'; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
  const saved = app.calls.find(call => call.url === 'mobile-save');
  assert.deepEqual(saved.body, { name: 'A.epub', type: 'application/epub+zip', size: mobileEpubBytes.length, bytes: mobileEpubBytes.toString('base64') });
  assert.ok(app.calls.findIndex(call => call.url === 'recovery') < app.calls.indexOf(saved));
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'figures', 'artifact', 'discard']);
  assert.equal(app.calls.find(call => call.body.action === 'artifact').body.snapshot_id, 'snapshot-1');
  assert.equal(app.calls.some(call => call.url === '/api/export/preview'), false);
  assert.equal(app.nodes.get('export-result').className, 'export-result ok');
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
});

test('mobile EPUB refuses pending changes and missing managed fonts without desktop fallback or accepting review', async () => {
  for (const settings of [{ choice: 'export' }, { noPending: true, requiredCapabilities: ['fonts'] }]) {
    const app = await fixture({ mobile: true, format: 'epub', ...settings });
    app.tab.isDirty = true; const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
    assert.equal(app.calls.some(call => call.body.action === 'artifact' || call.url === 'mobile-save'), false);
    if (settings.noPending) assert.match(app.nodes.get('export-result').textContent, /publication_fonts_unavailable/);
    else assert.deepEqual(clone(app.choices[0].buttons.map(button => button.id)), ['review', 'cancel']);
    assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
  }
});

test('mobile EPUB verifies frozen identity, MIME, mode, size and SHA before opening the system picker', async () => {
  for (const epubArtifact of [
    { snapshot_id: 'different' }, { snapshot_id: undefined }, { format: 'html' }, { mime: 'application/zip' },
    { mode: 'shared-layout' }, { encoding: 'utf8' }, { exported_copy: false }, { artifact_only: false },
    { size: mobileEpubBytes.length + 1 }, { size: String(mobileEpubBytes.length) }, { size: 32 * 1024 * 1024 + 1 },
    { sha256: '0'.repeat(64) }, { sha256: undefined }, { bytes_base64: '====' },
  ]) {
    const app = await fixture({ mobile: true, noPending: true, format: 'epub', epubArtifact });
    app.tab.isDirty = true; const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false, JSON.stringify(epubArtifact));
    assert.equal(app.nodes.get('export-result').className, 'export-result err');
    assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
    assert.equal(app.calls.filter(call => call.body.action === 'discard').length, 1);
  }
});

test('mobile EPUB rejects polluted OCF framing even when the returned size and SHA match those bytes', async () => {
  const damaged = [];
  for (const offset of [0, 8, 18, 22, 26, 28, 30, 38, mobileEpubBytes.length - 22, mobileEpubBytes.length - 4]) {
    const bytes = Buffer.from(mobileEpubBytes); bytes[offset] ^= 1; damaged.push(bytes);
  }
  damaged.push(mobileEpubBytes.subarray(0, 50), mobileEpubBytes.subarray(0, mobileEpubBytes.length - 1));
  for (const epubBytes of damaged) {
    const app = await fixture({ mobile: true, noPending: true, format: 'epub', epubBytes });
    const review = clone(app.snapshot); await app.run();
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    assert.equal(app.nodes.get('export-result').className, 'export-result err');
    assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
  }
});

test('mobile EPUB cancellation, readback refusal, missing bridge and recovery failure preserve the dirty source', async () => {
  for (const settings of [
    { nativeOutcome: { canceled: true } }, { nativeOutcome: { saved: true } }, { nativeFailure: true },
    { nativeMissing: true }, { recoveryFailure: true }, { artifactFailure: 'cancelled' },
    { artifactFailure: 'export_snapshot_resource_unavailable' }, { digestFailure: true },
  ]) {
    const app = await fixture({ mobile: true, noPending: true, format: 'epub', ...settings });
    app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content;
    const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
    assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
    assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess') || text.includes('secret')), false);
    if (settings.nativeMissing || settings.recoveryFailure || settings.artifactFailure || settings.digestFailure)
      assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    if (settings.artifactFailure === 'cancelled') assert.equal(app.nodes.get('export-result').textContent, 'task.cancelled');
  }
});

test('mobile EPUB discards a late artifact or canceled hash without opening the picker', async () => {
  for (const change of ['reopen', 'format', 'cancel']) {
    const gate = { entered: barrier(), release: barrier() };
    const app = await fixture({ mobile: true, noPending: true, format: 'epub', [change === 'cancel' ? 'holdDigest' : 'holdPdfArtifact']: gate });
    let canceled = false;
    const exporting = app.context.runExportOnce('epub-race', { isCancelled: () => canceled });
    await gate.entered.promise;
    if (change === 'reopen') vm.runInContext('exportOpenEpoch++', app.context);
    if (change === 'format') app.state.export.fmt = 'html';
    if (change === 'cancel') canceled = true;
    app.nodes.get('export-result').textContent = 'new panel'; gate.release.resolve(); await exporting;
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false); assertNoMobileReviewCommit(app);
    if (change !== 'cancel') assert.equal(app.nodes.get('export-result').textContent, 'new panel');
  }
});

test('mobile EPUB native acknowledgement cannot adopt a different document or newer edits', async () => {
  const gate = { entered: barrier(), release: barrier() };
  const app = await fixture({ mobile: true, noPending: true, format: 'epub', holdMobileSave: gate });
  const exporting = app.run(); assert.equal(app.run(), exporting); await gate.entered.promise;
  app.type('EPUB source edited while picker is open'); app.tab.isDirty = true; await app.review.flush(app.tab);
  const current = app.tab.content;
  const other = { id: 'other', path: 'Other.md', content: 'Other draft', original: 'Other original', isDirty: true };
  app.state.tabs.push(other); app.state.activeTabId = other.id; app.nodes.get('edit-area').value = other.content;
  gate.release.resolve(); await exporting;
  assert.equal(app.tab.content, current); assert.equal(app.tab.isDirty, true);
  assert.equal(other.content, 'Other draft'); assert.equal(app.nodes.get('edit-area').value, other.content);
  assert.equal(app.calls.filter(call => call.url === 'mobile-save').length, 1); assertNoMobileReviewCommit(app);
});

test('mobile HTML exports verified frozen bytes as a copy and keeps the dirty draft', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'html' });
  app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot);
  await app.run();
  const saved = app.calls.find(call => call.url === 'mobile-save');
  assert.deepEqual(saved.body, { name: 'A.html', type: 'text/html;charset=utf-8', size: mobileHtmlBytes.length, bytes: mobileHtmlBytes.toString('base64') });
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'figures', 'artifact', 'discard']);
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review);
  assert.equal(app.nodes.get('export-result').className, 'export-result ok');
  assertNoMobileReviewCommit(app);
});

test('mobile DOCX uses a frozen Word artifact and no desktop chooser, PDF projection or inherited TeX engine', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'docx', options: { pdf: { engine: 'xelatex' } }, trackCapabilities: true });
  app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
  const saved = app.calls.find(call => call.url === 'mobile-save');
  assert.deepEqual(saved.body, { name: 'A.docx', type: mobileDocxMime, size: mobileDocxBytes.length, bytes: mobileDocxBytes.toString('base64') });
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'figures', 'artifact', 'discard']);
  assert.equal(app.calls.some(call => call.url === '/api/export/preview' || call.url === 'capability'), false);
  assert.ok(app.calls.findIndex(call => call.url === 'recovery') < app.calls.indexOf(saved));
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review);
  assert.equal(app.nodes.get('export-result').className, 'export-result ok'); assertNoMobileReviewCommit(app);
});

test('mobile DOCX refuses frozen pending review instead of accepting it through a desktop export', async () => {
  const app = await fixture({ mobile: true, format: 'docx', choice: 'export' }), before = clone(app.snapshot);
  await app.run(); assert.deepEqual(app.snapshot, before);
  assert.deepEqual(clone(app.choices[0].buttons.map(button => button.id)), ['review', 'cancel']);
  assert.equal(app.calls.some(call => call.body.action === 'artifact' || call.url === 'mobile-save'), false); assertNoMobileReviewCommit(app);
});

test('mobile PPTX saves the frozen slide artifact with its preset after durable recovery and keeps draft/review', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pptx', cjk: true, requiredCapabilities: ['fonts'],
    options: { pptxLayout: 'pptx-chrome', pdf: { engine: 'xelatex' } }, trackCapabilities: true });
  app.tab.isDirty = true; app.tab.recoveryKey = 'slides-draft'; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
  const saved = app.calls.find(call => call.url === 'mobile-save'); assert.ok(saved);
  assert.deepEqual(saved.body, { name: 'A.pptx', type: mobilePptxMime, size: mobilePptxBytes.length, bytes: mobilePptxBytes.toString('base64') });
  const prepared = app.calls.find(call => call.body.action === 'prepare');
  assert.equal(prepared.body.format, 'pptx'); assert.equal(prepared.body.options.pptxLayout, 'pptx-chrome');
  const artifact = app.calls.find(call => call.body.action === 'artifact'); assert.equal(artifact.body.snapshot_id, 'snapshot-1');
  assert.ok(app.calls.findIndex(call => call.url === 'recovery') < app.calls.indexOf(saved));
  assert.equal(app.calls.some(call => call.url === '/api/export/preview' || call.url === 'capability'), false);
  assert.equal(app.calls.find(call => call.url === 'publication').body.options.pdf.engine, 'rust');
  assert.equal(app.calls.at(-1).body.action, 'discard');
  assert.equal(app.nodes.get('export-result').className, 'export-result ok');
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
});

test('mobile PPTX refuses frozen pending review without opening the picker or accepting any change', async () => {
  const app = await fixture({ mobile: true, format: 'pptx', choice: 'export' });
  app.tab.isDirty = true; app.tab.recoveryKey = 'pending-slides'; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
  assert.deepEqual(clone(app.choices[0].buttons.map(button => button.id)), ['review', 'cancel']);
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'discard']);
  assert.equal(app.calls.some(call => call.body.action === 'artifact' || call.url === 'mobile-save'), false);
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
});

test('mobile DOCX requires the complete frozen artifact envelope, valid ZIP framing, exact length and SHA', async () => {
  const changed = Buffer.from(mobileDocxBytes); changed[changed.length / 2 | 0] ^= 1;
  const notZip = Buffer.from('A preview image or PDF is not a Word file');
  for (const docxArtifact of [
    { snapshot_id: 'foreign' }, { format: 'pdf' }, { mime: 'application/zip' }, { mode: 'projection' }, { encoding: 'utf8' },
    { exported_copy: false }, { artifact_only: false }, { size: mobileDocxBytes.length + 1 }, { sha256: '0'.repeat(64) },
    { bytes_base64: changed.toString('base64') }, { bytes_base64: '%%%%' }, { size: 32 * 1024 * 1024 + 1 },
    { bytes_base64: notZip.toString('base64'), size: notZip.length, sha256: createHash('sha256').update(notZip).digest('hex') },
  ]) {
    const app = await fixture({ mobile: true, noPending: true, format: 'docx', docxArtifact });
    app.tab.isDirty = true; const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false); assert.equal(app.nodes.get('export-result').className, 'export-result err');
    assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
  }
});

test('mobile DOCX cancellation, missing renderer/resource, bridge failure and failed recovery never clear drafts', async () => {
  for (const setting of [
    { artifactFailure: 'cancelled' }, { artifactFailure: 'export_snapshot_resource_missing' }, { artifactFailure: 'export_snapshot_html_image_unsupported' }, { nativeOutcome: { canceled: true } },
    { nativeFailure: true }, { nativeOutcome: { saved: true } }, { recoveryFailure: true }, { nativeMissing: true },
  ]) {
    const app = await fixture({ mobile: true, noPending: true, format: 'docx', ...setting });
    app.tab.isDirty = true; const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
    assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
    assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess') || text.includes('secret')), false);
    if (setting.artifactFailure || setting.recoveryFailure || setting.nativeMissing) assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    if (setting.artifactFailure === 'cancelled') assert.equal(app.nodes.get('export-result').textContent, 'task.cancelled');
  }
});

test('mobile DOCX cannot apply an old picker result to another document or newer edits', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = await fixture({ mobile: true, noPending: true, format: 'docx', holdMobileSave: gate });
  const exporting = app.run(); await gate.entered.promise;
  app.type('New text while saving Word'); app.tab.isDirty = true; await app.review.flush(app.tab);
  const other = { id: 'other', content: 'Other draft', original: 'Other original', isDirty: true };
  app.state.tabs.push(other); app.state.activeTabId = other.id; app.nodes.get('edit-area').value = other.content;
  gate.release.resolve(); await exporting;
  assert.equal(app.tab.content, 'New text while saving Word'); assert.equal(app.tab.isDirty, true);
  assert.equal(app.nodes.get('edit-area').value, 'Other draft'); assert.equal(other.isDirty, true); assertNoMobileReviewCommit(app);
});

for (const language of ['zh-CN', 'en']) test('mobile DOCX HTML image refusal uses the actual ' + language + ' error translation and keeps the draft', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'docx', artifactFailure: 'export_snapshot_html_image_unsupported' });
  const stateSource = fs.readFileSync(path.join(__dirname, '../assets/js/core/state.js'), 'utf8');
  vm.runInContext(fs.readFileSync(path.join(__dirname, '../assets/js/core/i18n.js'), 'utf8'), app.context);
  app.context.i18n = app.context.window.i18n;
  app.context.i18n.dict = JSON.parse(fs.readFileSync(path.join(__dirname, '../assets/i18n', language + '.json'), 'utf8'));
  app.context.i18n.fallbackDict = JSON.parse(fs.readFileSync(path.join(__dirname, '../assets/i18n/en.json'), 'utf8'));
  vm.runInContext(stateSource.slice(stateSource.indexOf('function apiMessage('), stateSource.indexOf('\nfunction setProgress(')), app.context);
  app.tab.isDirty = true; const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
  const message = app.context.i18n.t('error.export_snapshot_html_image_unsupported');
  assert.ok(app.nodes.get('export-result').textContent.includes(message));
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
});

test('mobile DOCX discards a late artifact after the export panel changes', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = await fixture({ mobile: true, noPending: true, format: 'docx', holdPdfArtifact: gate });
  const exporting = app.run(); await gate.entered.promise; vm.runInContext('exportOpenEpoch++', app.context);
  app.nodes.get('export-result').textContent = 'new panel'; gate.release.resolve(); await exporting;
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), false); assert.equal(app.nodes.get('export-result').textContent, 'new panel'); assertNoMobileReviewCommit(app);
});

test('mobile HTML refuses pending review, altered artifacts and canceled system saves', async () => {
  const pending = await fixture({ mobile: true, format: 'html', choice: 'export' });
  const original = clone(pending.snapshot); await pending.run();
  assert.deepEqual(pending.snapshot, original);
  assert.equal(pending.calls.some(call => call.body.action === 'artifact' || call.url === 'mobile-save'), false);
  for (const settings of [
    { htmlArtifact: { sha256: '0'.repeat(64) } },
    { htmlArtifact: { snapshot_id: 'different' } },
    { htmlArtifact: { size: mobileHtmlBytes.length + 1 } },
    { artifactFailure: 'cancelled' },
    { nativeOutcome: { canceled: true } },
    { nativeFailure: true },
  ]) {
    const app = await fixture({ mobile: true, noPending: true, format: 'html', ...settings });
    app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content;
    const draft = retainedMobileDraft(app); await app.run();
    assert.deepEqual(retainedMobileDraft(app), draft);
    assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess')), false);
    if (settings.htmlArtifact) assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    assertNoMobileReviewCommit(app);
  }
});

test('mobile PDF exports the frozen artifact bytes only after recovery and native readback, retaining the dirty source', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf' });
  app.tab.isDirty = true; app.tab.recoveryKey = 'keep-draft'; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot);
  await app.run();
  const artifact = app.calls.find(call => call.url === '/api/export/snapshot' && call.body.action === 'artifact');
  const saved = app.calls.find(call => call.url === 'mobile-save');
  assert.ok(artifact); assert.equal(artifact.body.snapshot_id, 'snapshot-1'); assert.equal(app.calls.some(call => call.url === '/api/export/preview'), false);
  assert.deepEqual(saved.body, { name: 'A.pdf', type: 'application/pdf', size: mobilePdfBytes.length, bytes: mobilePdfBytes.toString('base64') });
  assert.ok(app.calls.findIndex(call => call.url === 'recovery') < app.calls.indexOf(saved));
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review);
  assert.equal(app.choices.length, 0); assertNoMobileReviewCommit(app);
  assert.deepEqual(app.calls.filter(call => call.url === '/api/export/snapshot').map(call => call.body.action), ['prepare', 'figures', 'artifact', 'discard']);
  assert.equal(app.nodes.get('export-result').className, 'export-result ok');
  assert.match(app.nodes.get('export-result').textContent, /storage\.draftKept/);
});

test('mobile PDF cannot accept pending changes even if a stale choice returns export', async () => {
  const app = await fixture({ mobile: true, format: 'pdf', choice: 'export' });
  const before = clone(app.snapshot); await app.run();
  assert.deepEqual(app.snapshot, before);
  assert.deepEqual(clone(app.choices[0].buttons.map(button => button.id)), ['review', 'cancel']);
  assert.equal(app.calls.some(call => call.url === 'mobile-save' || call.url === '/api/export/preview'), false);
  assert.equal(app.nodes.get('export-result').className.includes(' ok'), false);
  assertNoMobileReviewCommit(app);
});

test('mobile PDF waits for the native acknowledgement and never adopts a late result over newer edits or pending AI changes', async () => {
  const gate = { entered: barrier(), release: barrier() };
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', holdMobileSave: gate });
  const exporting = app.run(), duplicate = app.run(); assert.equal(exporting, duplicate);
  await gate.entered.promise;
  assert.equal(app.nodes.get('export-result').className.includes(' ok'), false);
  assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess')), false);
  app.type('AI A / AI B + hand input'); await app.review.flush(app.tab);
  const stamp = await app.review.capture(app.tab);
  await app.review.propose([{ from: stamp.content.length, to: stamp.content.length, insert: ' / AI C' }], stamp, app.tab);
  const current = app.tab.content;
  const other = { id: 'other-mobile-tab', path: 'Other.md', content: 'Other typed text', original: 'Other original', isDirty: true };
  app.state.tabs.push(other); app.state.activeTabId = other.id; app.nodes.get('edit-area').value = other.content;
  gate.release.resolve(); await exporting;
  assert.equal(app.tab.content, current); assert.ok(current.includes('hand input') && current.includes('AI C'));
  assert.equal(other.content, 'Other typed text'); assert.equal(app.nodes.get('edit-area').value, other.content);
  assert.equal(app.snapshot.changes.at(-1).decision, 'pending');
  assert.equal(app.calls.filter(call => call.url === 'mobile-save').length, 1);
  assertNoMobileReviewCommit(app);
});

for (const outcome of [
  { name: 'picker cancellation', nativeOutcome: { canceled: true }, canceled: true },
  { name: 'write/readback failure', nativeFailure: true },
  { name: 'unverified save acknowledgement', nativeOutcome: { saved: true } },
  { name: 'empty acknowledgement', nativeOutcome: null },
]) test('mobile PDF ' + outcome.name + ' preserves the source and never reports success', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', ...outcome });
  app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content;
  const draft = retainedMobileDraft(app), review = clone(app.snapshot); await app.run();
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review);
  assert.equal(app.nodes.get('export-result').className, outcome.canceled ? 'export-result' : 'export-result err');
  assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess') || text.includes('secret')), false);
  assertNoMobileReviewCommit(app);
  assert.equal(app.calls.filter(call => call.body.action === 'discard').length, 1);
});

test('mobile PDF stops before native saving when recovery is not durable or its bridge is unavailable', async () => {
  for (const setting of ['recoveryFailure', 'nativeMissing']) {
    const app = await fixture({ mobile: true, noPending: true, format: 'pdf', [setting]: true });
    const before = clone(app.snapshot); await app.run();
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess')), false);
    assert.deepEqual(app.snapshot, before); assertNoMobileReviewCommit(app);
  }
});

test('mobile PDF rejects page projections, malformed data, and oversized artifacts before opening a picker', async () => {
  for (const pdfArtifact of [
    { format: 'docx' }, { mode: 'shared-layout' }, { pages: 0 }, { pages: 1.5 }, { bytes_base64: null }, { bytes_base64: '' },
    { bytes_base64: 'not base64' }, { bytes_base64: '====' }, { bytes_base64: Buffer.from('not a PDF').toString('base64') },
    { bytes_base64: 'A'.repeat(Math.ceil((32 * 1024 * 1024) / 3) * 4 + 4) },
  ]) {
    const app = await fixture({ mobile: true, noPending: true, format: 'pdf', pdfArtifact });
    await app.run();
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    assert.equal(app.nodes.get('export-result').className, 'export-result err');
    assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess')), false);
    assertNoMobileReviewCommit(app);
  }
});

test('mobile PDF discards a late render without opening a picker or changing a reopened export panel', async () => {
  for (const change of ['reopen', 'format']) {
    const gate = { entered: barrier(), release: barrier() };
    const app = await fixture({ mobile: true, noPending: true, format: 'pdf', holdPdfArtifact: gate });
    const exporting = app.run(); await gate.entered.promise;
    if (change === 'reopen') vm.runInContext('exportOpenEpoch++', app.context); else app.state.export.fmt = 'html';
    app.nodes.get('export-result').textContent = 'new panel';
    gate.release.resolve(); await exporting;
    assert.equal(app.nodes.get('export-result').textContent, 'new panel');
    assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
    assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess')), false);
    assertNoMobileReviewCommit(app);
  }
});

test('mobile PDF preserves a reopened panel while reporting an already verified saved copy', async () => {
  const gate = { entered: barrier(), release: barrier() };
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', holdMobileSave: gate });
  const exporting = app.run(); await gate.entered.promise;
  vm.runInContext('exportOpenEpoch++', app.context);
  app.nodes.get('export-result').textContent = 'new panel';
  gate.release.resolve(); await exporting;
  assert.equal(app.nodes.get('export-result').textContent, 'new panel');
  assert.ok(app.toasts.some(text => text.includes('toast.exportSuccess') && text.includes('storage.draftKept')));
  assertNoMobileReviewCommit(app);
});

test('mobile PDF render cancellation does not open a picker or claim an export failure', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', artifactFailure: 'cancelled' });
  await app.run();
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
  assert.equal(app.nodes.get('export-result').textContent, 'task.cancelled');
  assert.equal(app.toasts.some(text => text.includes('toast.exportSuccess') || text.includes('toast.exportFailed')), false);
  assertNoMobileReviewCommit(app);
});

for (const [name, pdfArtifact] of [
  ['missing ok', { ok: undefined }], ['wrong frozen ID', { snapshot_id: 'another-snapshot' }], ['missing frozen ID', { snapshot_id: undefined }],
  ['wrong MIME', { mime: 'text/html;charset=utf-8' }], ['missing MIME', { mime: undefined }], ['wrong encoding', { encoding: 'utf8' }],
  ['missing copy proof', { exported_copy: undefined }], ['missing artifact-only proof', { artifact_only: undefined }],
  ['non-artifact output', { artifact_only: false }], ['wrong length', { size: mobilePdfBytes.length + 1 }],
  ['negative length', { size: -1 }], ['string length', { size: String(mobilePdfBytes.length) }], ['missing length', { size: undefined }],
  ['wrong digest', { sha256: '0'.repeat(64) }], ['missing digest', { sha256: undefined }], ['malformed digest', { sha256: 'invalid' }],
  ['unsafe page count', { pages: Number.MAX_SAFE_INTEGER + 1 }], ['missing page count', { pages: undefined }],
]) test('mobile PDF rejects ' + name + ' before system saving while retaining source and review', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', pdfArtifact });
  app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content; const draft = retainedMobileDraft(app), review = clone(app.snapshot);
  await app.run();
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), false); assert.equal(app.nodes.get('export-result').className, 'export-result err');
  assert.deepEqual(retainedMobileDraft(app), draft); assert.deepEqual(app.snapshot, review); assertNoMobileReviewCommit(app);
  assert.equal(app.calls.filter(call => call.body.action === 'discard').length, 1);
});

test('mobile PDF detects altered binary bytes even when its PDF header and declared length still match', async () => {
  const bytes = Buffer.from(mobilePdfBytes); bytes[bytes.length - 2] ^= 1;
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', pdfArtifact: { bytes_base64: bytes.toString('base64') } });
  await app.run(); assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
  assert.equal(app.nodes.get('export-result').className, 'export-result err'); assertNoMobileReviewCommit(app);
});

test('mobile PDF rejects a non-PDF even if the artifact supplies a matching length and SHA', async () => {
  const bytes = Buffer.from('HTML or another artifact is not a PDF');
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', pdfArtifact: {
    bytes_base64: bytes.toString('base64'), size: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') } });
  await app.run(); assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
  assert.equal(app.nodes.get('export-result').className, 'export-result err'); assertNoMobileReviewCommit(app);
});

for (const digest of ['missing', 'failure']) test('mobile PDF requires a successful WebCrypto digest: ' + digest, async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', digestFailure: digest === 'failure' });
  if (digest === 'missing') delete app.context.window.crypto.subtle;
  app.tab.isDirty = true; const draft = retainedMobileDraft(app); await app.run();
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), false); assert.equal(app.nodes.get('export-result').className, 'export-result err');
  assert.deepEqual(retainedMobileDraft(app), draft); assert.equal(app.toasts.some(text => text.includes('secret')), false); assertNoMobileReviewCommit(app);
});

test('mobile PDF canceled during SHA verification retains the durable draft and never opens the picker', async () => {
  const gate = { entered: barrier(), release: barrier() }, app = await fixture({ mobile: true, noPending: true, format: 'pdf', holdDigest: gate });
  app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content; const draft = retainedMobileDraft(app); let cancelled = false;
  const exporting = app.context.runExportOnce('export-digest-cancel', { isCancelled: () => cancelled });
  await gate.entered.promise; cancelled = true; gate.release.resolve(); await exporting;
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), false); assert.equal(app.nodes.get('export-result').textContent, 'task.cancelled');
  assert.deepEqual(retainedMobileDraft(app), draft); assertNoMobileReviewCommit(app);
});

function missingPreview(app, id, language = 'en') {
  const base = path.join(__dirname, '../assets/i18n');
  const strings = JSON.parse(fs.readFileSync(path.join(base, language + '.json'), 'utf8'));
  const fallback = JSON.parse(fs.readFileSync(path.join(base, 'en.json'), 'utf8'));
  const element = (tag = 'div') => ({ tagName: tag.toUpperCase(), textContent: '', children: [], disabled: false,
    replaceChildren(...nodes) { this.children = nodes; }, append(...nodes) { this.children.push(...nodes); }, setAttribute() {},
    classList: { add() {}, remove() {} } });
  const host = element(), button = element('button');
  for (const [id, node] of [['export-preview-capability', host], ['export-preview-card', element()], ['export-preview-paper-meta', element()],
    ['export-preview-prev-btn', element('button')], ['export-preview-next-btn', element('button')], ['export-run', button]]) app.nodes.set(id, node);
  app.context.document.createElement = element;
  app.context._t = key => strings[key] ?? fallback[key] ?? key;
  app.context.previewMissing = { id, code: { pdfium: 'pdf_engine_unavailable', fonts: 'publication_fonts_unavailable', typst: 'typst_engine_unavailable' }[id] };
  vm.runInContext('nativeExportPreview.missingCapability = previewMissing; renderNativeExportCapabilityRequired(nativeExportPreview.generation);', app.context);
  return { host, button, strings };
}

for (const format of ['pdf', 'docx']) for (const language of ['zh-CN', 'en']) test('mobile ' + format + ' preview-only limitation in ' + language + ' offers no unsupported install and still exports a verified copy', async () => {
  const app = await fixture({ mobile: true, noPending: true, format, trackCapabilities: true });
  const { host, button, strings } = missingPreview(app, 'pdfium', language);
  assert.equal(host.children.filter(node => node.tagName === 'BUTTON').length, 0);
  assert.equal(host.children[0].textContent, strings['export.' + format + 'PreviewUnavailable'] + ' ' + strings['export.' + format + 'SaveWithoutPreview']);
  assert.equal(button.disabled, false); assert.equal(app.nodes.get('export-preview-prev-btn').disabled, true);
  assert.equal(app.nodes.get('export-preview-next-btn').disabled, true);
  await app.run(); assert.equal(app.nodes.get('export-result').className, 'export-result ok');
  assert.equal(app.calls.filter(call => call.url === 'mobile-save').length, 1);
  assert.equal(app.calls.some(call => call.url === 'capability' && call.body.id === 'pdfium'), false); assertNoMobileReviewCommit(app);
});

test('mobile PDF without a system-save bridge does not promise an available export', async () => {
  const app = await fixture({ mobile: true, noPending: true, format: 'pdf', nativeMissing: true });
  const { host, strings } = missingPreview(app, 'pdfium');
  assert.equal(host.children[0].textContent, strings['export.pdfPreviewUnavailable']);
  assert.equal(host.children.filter(node => node.tagName === 'BUTTON').length, 0);
  await app.run(); assert.equal(app.calls.some(call => call.url === 'mobile-save'), false);
  assert.equal(app.calls.some(call => call.body.action === 'artifact'), false);
});

for (const [mobile, format, id] of [[false, 'pdf', 'pdfium'], [false, 'pdf', 'fonts'], [false, 'pdf', 'typst']]) test(`missing ${id} retains its existing installation flow for ${mobile ? 'mobile' : 'desktop'} ${format}`, async () => {
  const app = await fixture({ mobile, noPending: true, format }); const { host, strings } = missingPreview(app, id);
  assert.equal(host.children.filter(node => node.tagName === 'BUTTON').length, 1);
  assert.equal(host.children[0].textContent, strings['error.' + app.context.previewMissing.code]);
});

for (const [format, id] of [['docx', 'fonts'], ['pdf', 'fonts'], ['pdf', 'typst']]) test(`mobile ${format} missing ${id} reports the current management limitation instead of offering an invalid install`, async () => {
  const app = await fixture({ mobile: true, noPending: true, format }); const { host, strings } = missingPreview(app, id);
  assert.equal(host.children.filter(node => node.tagName === 'BUTTON').length, 0);
  assert.equal(host.children[0].textContent, (id === 'fonts' ? strings['capability.fontsMissing'] + ' ' : '') + strings['error.capability_install_unavailable']);
  assert.equal(host.children[0].textContent.includes(strings['export.pdfSaveWithoutPreview']), false);
});

for (const format of ['pdf', 'docx']) for (const ready of [false, true]) test(`mobile ${format} with production capability checks ${ready ? 'uses installed fonts' : 'stops for missing fonts without an installation attempt'}`, async () => {
  const app = await fixture({ mobile: true, noPending: true, format });
  app.tab.isDirty = true; app.tab._recoveryContent = app.tab.content; const before = retainedMobileDraft(app), capabilityCalls = [];
  const fetch = app.context.apiFetch;
  app.context.apiFetch = async (url, options) => {
    if (url !== '/api/capabilities/packs') return fetch(url, options);
    const body = JSON.parse(options.body); capabilityCalls.push(body);
    const result = body.action === 'publication_fonts_needed' ? { ok: true, required: true }
      : body.action === 'status' ? { ok: true, ready, installed: ready, present: ready } : assert.fail('unexpected managed write/catalog: ' + body.action);
    return { ok: true, json: async () => result };
  };
  vm.runInContext(fs.readFileSync(path.join(__dirname, '../assets/js/core/capabilities.js'), 'utf8'), app.context);
  app.context.ReadMDCapabilities = app.context.window.ReadMDCapabilities;
  await app.run();
  assert.equal(app.calls.some(call => call.url === 'mobile-save'), ready);
  assert.equal(app.calls.some(call => call.body.action === 'artifact'), ready);
  assert.equal(capabilityCalls.every(body => ['publication_fonts_needed', 'status'].includes(body.action)), true);
  assert.deepEqual(retainedMobileDraft(app), before); assertNoMobileReviewCommit(app);
  if (!ready) assert.match(app.toasts.at(-1), /not supported on this device yet/);
});
