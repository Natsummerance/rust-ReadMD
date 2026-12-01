'use strict';
// Production frontend with an authenticated API/DOM protocol double. These
// checks do not certify TLS, native mobile permissions or a two-device handoff.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { randomUUID, randomFillSync, createHash } = require('node:crypto');
const source = fs.readFileSync(path.join(__dirname, '../assets/js/features/mobile-handoff.js'), 'utf8');
const html = fs.readFileSync(path.join(__dirname, '../assets/index.html'), 'utf8');
const clone = value => JSON.parse(JSON.stringify(value));
const PROTOCOL = 'readmd-handoff-tls13-rpk-v1';
const ID = '06cf0484-40e1-4a12-a9d3-c1d28e266d65';
const RETURN = '1b500d87-bd96-43b4-891f-e252f0f68ea2';
const ORIGINAL = '/private/Synthetic/Original/PRIVATE-NAME.md';
const COPY = '/private/Synthetic/App/mobile-handoff/received/Working.md';
const CANDIDATE = '/private/Synthetic/App/mobile-handoff/returns/working/Working.md';
const key = Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), Buffer.alloc(32, 5)]).toString('base64');
const invitation = { protocol: PROTOCOL, transfer_id: ID, host: '192.168.1.25', port: 23456, sender_public_key: key, sender_fingerprint: createHash('sha256').update(Buffer.from(key, 'base64')).digest('hex') };
const inviteText = value => 'READMD1:' + Buffer.from(JSON.stringify(value || invitation)).toString('base64url');
const barrier = () => { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; };
const turn = () => new Promise(resolve => setImmediate(resolve));
function row(role = 'sender', extra = {}) {
  return { ok: true, protocol: PROTOCOL, transfer_id: ID, role, state: 'awaiting_confirmation', verification_code: 'A1B2-C3D4-E5F6-0708-090A-0B0C',
    identity_fingerprint: 'a'.repeat(64), peer_fingerprint: 'b'.repeat(64), local_confirmed: false, peer_confirmed: false, error_code: null,
    invitation: clone(invitation), document: null, receive_pending: false, pending_returns: [], pending_sends: [], retained: true, listening: true, ...extra };
}
function element(tag = 'div') {
  const attrs = new Map(), classes = new Set(), handlers = new Map(), properties = new Map();
  return { tagName: tag.toUpperCase(), dataset: {}, children: [], value: '', textContent: '', disabled: false, hidden: false, checked: false, open: false,
    style: { getPropertyValue: name => properties.get(name) || '', setProperty: (name, value) => properties.set(name, value) },
    classList: { add: name => classes.add(name), remove: name => classes.delete(name), contains: name => classes.has(name), toggle(name, on) { if (on === undefined) on = !classes.has(name); on ? classes.add(name) : classes.delete(name); return on; } },
    setAttribute(name, value) { attrs.set(name, String(value)); }, getAttribute: name => attrs.get(name),
    addEventListener(type, fn) { if (!handlers.has(type)) handlers.set(type, []); handlers.get(type).push(fn); },
    async emit(type, fields = {}) { let result; for (const fn of handlers.get(type) || []) result = await fn({ target: this, currentTarget: this, type, isTrusted: false, ...fields }); return result; },
    appendChild(child) { this.children.push(child); return child; }, replaceChildren(...children) { this.children = children; },
    querySelector(selector) { return selector === 'span' ? this.children.find(el => el.tagName === 'SPAN') : null; }, querySelectorAll() { return []; }, focus() {}, select() {},
    scrolls: [], scrollIntoView(options) { this.scrolls.push(clone(options)); },
  };
}
async function fixture(options = {}) {
  const calls = [], nodes = new Map(), timers = new Map(), listeners = new Map(), frames = new Map(), viewportListeners = new Map(); let timerId = 0, frameId = 0;
  const viewport = options.viewport ? { ...options.viewport, addEventListener(type, fn) { viewportListeners.set(type, fn); } } : undefined;
  const modalHtml = html.slice(html.indexOf('<div id="handoff-modal"'), html.indexOf('<div id="url-modal"'));
  const translated = [], labeled = [];
  for (const match of modalHtml.matchAll(/<([a-z][a-z0-9]*)\b([^>]*)>/gi)) {
    const attrs = match[2], el = element(match[1]), id = attrs.match(/\bid="([^"]+)"/)?.[1];
    if (id) nodes.set(id, el);
    for (const [name, group] of [['text', translated], ['label', labeled]]) {
      const value = attrs.match(new RegExp(`data-handoff-${name}="([^"]+)"`))?.[1];
      if (value) { el.dataset[name === 'text' ? 'handoffText' : 'handoffLabel'] = value; group.push(el); }
    }
    if (/\bclass="[^"]*\bhidden\b/.test(attrs)) el.classList.add('hidden');
    if (/(?:^|\s)hidden(?:\s|$)/.test(attrs)) el.hidden = true;
  }
  const entry = element('button'); entry.hidden = true; entry.classList.add('hidden'); entry.appendChild(element('span')); nodes.set('btn-mobile-handoff', entry);
  nodes.get('handoff-modal').querySelectorAll = selector => selector === '[data-handoff-text]' ? translated : selector === '[data-handoff-label]' ? labeled : [];
  const initial = { id: 'source-tab', path: ORIGINAL, revision: 'c'.repeat(64), content: 'Unsaved source\r\n', original: 'Saved original\r\n', isDirty: true, editGeneration: 3, webAssets: [], ...(options.tab || {}) };
  const state = { tabs: [initial], activeTabId: initial.id, editing: true, webAssets: [], ...(options.state || {}) };
  let editor = options.content ?? initial.content;
  const current = () => state.tabs.find(tab => tab.id === state.activeTabId);
  const snapshots = new Map([[initial, { document_id: 'source-review', generation: 2, review_revision: 4, revision: 'd'.repeat(64), content: editor.replace(/\r\n?/g, '\n'), changes: [], ...(options.review || {}) }]]);
  const records = new Map((options.rows || []).map(value => [value.transfer_id, clone(value)]));
  const response = (data, ok = true) => ({ ok, status: ok ? 200 : 409, json: async () => clone(data) });
  const document = { readyState: 'complete', activeElement: null, getElementById: id => nodes.get(id) || null, createElement: element, addEventListener() {} };
  for (const node of nodes.values()) {
    node.focusCount = 0; node.blurCount = 0;
    node.focus = () => {
      if (document.activeElement === node) return;
      document.activeElement?.blur(); document.activeElement = node; ++node.focusCount; void node.emit('focus');
    };
    node.blur = () => {
      if (document.activeElement !== node) return;
      document.activeElement = null; ++node.blurCount; void node.emit('blur');
    };
  }
  const window = {
    visualViewport: viewport,
    requestAnimationFrame(fn) { const id = ++frameId; frames.set(id, fn); return id; }, cancelAnimationFrame: id => frames.delete(id),
    crypto: { randomUUID, getRandomValues: bytes => randomFillSync(bytes) },
    i18n: { currentLang: options.language || 'zh-CN', t: key => key },
    ReadMDModal: { open(id) { nodes.get(id).classList.remove('hidden'); }, close(id) { nodes.get(id).classList.add('hidden'); } },
    ReadMDRecovery: { async flush() { calls.push({ kind: 'recovery' }); return !options.recoveryFailure; } },
    ReadMDReview: {
      snapshot: tab => snapshots.get(tab), lf: value => value.replace(/\r\n?/g, '\n'), busy: () => options.reviewBusy || false,
      async capture(tab) {
        calls.push({ kind: 'capture' }); const value = current() === tab && state.editing ? editor : (tab.isDirty ? tab.content : tab.original);
        await options.capture?.(tab, api);
        const snapshot = snapshots.get(tab); return { tabId: tab.id, document_id: snapshot.document_id, generation: snapshot.generation, review_revision: snapshot.review_revision, content: value.replace(/\r\n?/g, '\n'), editGeneration: tab.editGeneration };
      },
    },
    ReadMDAiHarness: { hasTask: () => options.aiBusy || false }, ReadMDLifecycle: { busy: () => false }, ReadMDSession: { busy: () => false, restoring: () => false },
    addEventListener(type, fn) { listeners.set(type, fn); },
  };
  if (options.missingRecovery) delete window.ReadMDRecovery;
  async function apiFetch(url, opts) {
    assert.equal(url, '/api/mobile-handoff', 'Handoff never calls save/review resolve or a remote browser origin');
    assert.equal(opts.method, 'POST');
    const body = JSON.parse(opts.body); calls.push({ kind: 'api', body: clone(body) });
    const custom = await options.request?.(body, api); if (custom) return response(custom.data || custom, custom.ok !== false);
    let value = records.get(body.transfer_id || ID);
    switch (body.action) {
      case 'info': return response({ ok: true, protocol: PROTOCOL, identity_fingerprint: 'a'.repeat(64), local_ipv4: '192.168.1.5', retained_return_retry: true, ...(options.info || {}) }, !options.infoFailure);
      case 'create': value = row('sender', { state: 'waiting_peer', peer_fingerprint: '', verification_code: '', ...(options.created || {}) }); records.set(ID, value); return response(value);
      case 'join': value = row('receiver', options.joined || {}); records.set(ID, value); return response(value);
      case 'status': return response(body.transfer_id ? value : { ok: true, transfers: [...records.values()] });
      case 'confirm': value.local_confirmed = true; if (value.peer_confirmed) value.state = 'ready'; return response(value);
      case 'receive':
        assert.equal(value.local_confirmed && value.peer_confirmed, true);
        value.document = { path: COPY, name: 'Working.md', base_revision: 'c'.repeat(64), revision: 'e'.repeat(64) }; value.state = 'received'; return response(value);
      case 'return': return response({ ok: true, transfer_id: ID, receipt: { return_id: body.return_id, receipt: 'f'.repeat(64), persisted: true, pending_review: true }, retained: true });
      case 'stop': value.state = 'stopped'; value.listening = false; return response(value);
      case 'resume': value.state = 'ready'; value.listening = true; value.invitation.port++; return response(value);
      default: throw Error('Unexpected action ' + body.action);
    }
  }
  async function openDocumentPath(at, opts) {
    calls.push({ kind: 'open', path: at, options: clone(opts) });
    const tab = { id: 'copy-' + state.tabs.length, path: at, revision: 'e'.repeat(64), original: 'Received body', content: 'Received body', isDirty: false, editGeneration: 0, webAssets: [], browserCopy: opts.browserCopy };
    state.tabs.push(tab); state.activeTabId = tab.id; state.editing = false;
    snapshots.set(tab, { document_id: tab.id, generation: 1, review_revision: 1, changes: [], content: tab.content });
  }
  const api = { calls, nodes, state, initial, snapshots, records, window, document, current, viewport, frames, setContent(value) { editor = value; },
    viewportEvent(type, bounds = {}) { Object.assign(viewport, bounds); viewportListeners.get(type)?.(); },
    windowEvent(type) { listeners.get(type)?.(); },
    async frame() { const pending = [...frames]; frames.clear(); for (const [, fn] of pending) fn(); await turn(); },
    action: name => calls.filter(call => call.kind === 'api' && call.body.action === name), text: id => nodes.get('handoff-' + id).textContent,
    async select(id = ID) { nodes.get('handoff-transfers').value = id; await nodes.get('handoff-transfers').emit('change'); await turn(); },
    async tick() { for (const fn of timers.values()) await fn(); await turn(); },
  };
  const context = vm.createContext({ window, document, state, apiFetch, getActiveTab: current, getEditContent: () => editor,
    openDocumentPath, switchTab: async id => { calls.push({ kind: 'switch', id }); state.activeTabId = id; state.editing = false; },
    setInterval(fn) { const id = ++timerId; timers.set(id, fn); return id; }, clearInterval: id => timers.delete(id),
    AbortSignal, TextEncoder, Uint8Array, btoa: s => Buffer.from(s, 'binary').toString('base64'), atob: s => Buffer.from(s, 'base64').toString('binary'), navigator: { clipboard: { writeText: async value => calls.push({ kind: 'copy', value }) } }, console,
  });
  vm.runInContext(source, context); api.handoff = window.ReadMDMobileHandoff;
  await turn(); return api;
}

test('entry stays hidden until the exact safe protocol and local retention services are available', async () => {
  for (const options of [{ infoFailure: true }, { info: { protocol: 'old-insecure-handoff' } }, { missingRecovery: true }]) {
    const a = await fixture(options); assert.equal(a.nodes.get('btn-mobile-handoff').hidden, true); assert.equal(await a.handoff.open(), false);
  }
  const a = await fixture(); assert.equal(a.nodes.get('btn-mobile-handoff').hidden, false);
});

test('send freezes and retains unsaved content without saving, accepting or clearing the source', async () => {
  const a = await fixture(); const before = clone(a.initial);
  assert.equal(await a.handoff.create(), true);
  assert.deepEqual(a.action('create')[0].body, { action: 'create', path: ORIGINAL, content: 'Unsaved source\r\n', base_revision: 'c'.repeat(64) });
  assert.deepEqual(a.initial, before); assert(a.calls.findIndex(c => c.kind === 'recovery') < a.calls.findIndex(c => c.body?.action === 'create'));
  const invitationValue = a.nodes.get('handoff-invitation').value;
  assert(invitationValue.startsWith('READMD1:')); assert(!invitationValue.includes('sender_public_key')); assert(!invitationValue.includes('PRIVATE-NAME'));
  assert.equal(JSON.stringify([...a.nodes.values()].map(el => el.textContent)).includes('/private/'), false);
});

for (const [name, options] of [
  ['pending AI changes', { review: { changes: [{ decision: 'pending' }] } }],
  ['review conflict', { review: { changes: [{ decision: 'conflict' }] } }],
  ['review recovery', { review: { recovery: { reason: 'external_change' } } }],
  ['save intent', { review: { save_intent: { id: 'retained' } } }],
  ['review restoration', { tab: { _reviewRestorePending: true } }],
  ['staged resources', { tab: { webAssets: [{ path: '/private/staging/image.png' }] } }],
  ['active AI task', { aiBusy: true }],
  ['failed local retention', { recoveryFailure: true }],
  ['new unsaved document', { tab: { path: null, isVirtual: true } }],
]) test(name + ' blocks sending without losing local state', async () => {
  const a = await fixture(options), before = clone(a.initial);
  assert.equal(await a.handoff.create(), false); assert.equal(a.action('create').length, 0); assert.deepEqual(a.initial, before); assert(a.text('notice').length > 12);
});

test('editing during review capture cannot send a stale snapshot', async () => {
  const a = await fixture({ capture: async (_tab, app) => app.setContent('Newer edit') });
  assert.equal(await a.handoff.create(), false); assert.equal(a.action('create').length, 0);
});

test('join only establishes a pairing; both confirmations and explicit receive remain separate', async () => {
  const a = await fixture(); await a.handoff.open(); a.nodes.get('handoff-join-input').value = inviteText();
  assert.equal(await a.handoff.join(), true); assert.equal(a.action('confirm').length, 0); assert.equal(a.action('receive').length, 0);
  assert.equal(await a.handoff.confirm(), false); assert.equal(a.action('confirm').length, 0);
  a.nodes.get('handoff-checked').checked = true;
  assert.equal(await a.handoff.confirm(), true); assert.equal(a.action('confirm').length, 1);
  assert.equal(a.action('confirm')[0].body.verification_code, a.text('code'));
  assert.equal(await a.handoff.receive(), false); assert.equal(a.action('receive').length, 0);
  a.records.get(ID).peer_confirmed = true; await a.handoff.refresh();
  assert.equal(a.action('receive').length, 0, 'status never fetches a document');
  assert.equal(await a.handoff.receive(), true); assert.equal(a.calls.find(c => c.kind === 'open').options.browserCopy, true);
  assert.equal(a.initial.isDirty, true); assert.equal(a.initial.content, 'Unsaved source\r\n');
});

test('comparison code changes revoke the displayed confirmation instead of confirming stale identity', async () => {
  const a = await fixture(); a.nodes.get('handoff-join-input').value = inviteText(); await a.handoff.join();
  a.nodes.get('handoff-checked').checked = true; a.records.get(ID).verification_code = 'DIFFERENT-CODE';
  assert.equal(await a.handoff.confirm(), false); assert.equal(a.action('confirm').length, 0); assert.equal(a.nodes.get('handoff-checked').checked, false);
});

test('invalid or public-network invitation does not initiate a connection', async () => {
  for (const input of ['{"path":"/private/secret"}', inviteText({ ...invitation, host: '8.8.8.8' }), inviteText({ ...invitation, protocol: 'wrong' })]) {
    const a = await fixture(); a.nodes.get('handoff-join-input').value = input;
    assert.equal(await a.handoff.join(), false); assert.equal(a.action('join').length, 0);
    assert(!a.text('notice').includes('/private/secret'));
  }
});

test('an incomplete receive cannot open a partial document', async () => {
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true })], request: body => body.action === 'receive' ? { data: row('receiver', { local_confirmed: true, peer_confirmed: true, document: null, receive_pending: true }) } : null });
  await a.handoff.open(); await a.select();
  assert.equal(await a.handoff.receive(), false); assert.equal(a.calls.filter(c => c.kind === 'open').length, 0);
});

test('closing the panel while receiving retains the result without opening over a newer user action', async () => {
  const entered = barrier(), release = barrier();
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true })], request: async body => {
    if (body.action !== 'receive') return null;
    entered.resolve(); await release.promise;
    return row('receiver', { state: 'received', local_confirmed: true, peer_confirmed: true, document: { path: COPY, name: 'Working.md' } });
  } });
  await a.handoff.open(); await a.select(); const pending = a.handoff.receive(); await entered.promise;
  a.handoff.close(); release.resolve(); assert.equal(await pending, true);
  assert.equal(a.calls.filter(call => call.kind === 'open').length, 0); assert.equal(a.current(), a.initial); assert.equal(a.initial.isDirty, true);
});

test('returns are bound to the explicitly opened received copy and retry the same immutable operation ID', async () => {
  let attempts = 0;
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true })], request: body => body.action === 'return' && attempts++ === 0 ? { ok: false, data: { ok: false, error_code: 'handoff_network_or_identity', error: '/private/SECRET-PATH', return_id: body.return_id } } : null });
  await a.handoff.open(); await a.select(); assert.equal(await a.handoff.returnDraft(), false); assert.equal(a.action('return').length, 0);
  await a.handoff.receive(); const received = a.current(); received.isDirty = true; received.content = 'Edited phone copy';
  const sourceBefore = clone(a.initial);
  assert.equal(await a.handoff.returnDraft(), false); assert(!a.text('notice').includes('SECRET-PATH'));
  assert.equal(await a.handoff.returnDraft(), true);
  const sent = a.action('return'); assert.equal(sent.length, 2); assert.equal(sent[0].body.return_id, sent[1].body.return_id); assert.equal(sent[0].body.content, 'Edited phone copy');
  assert.deepEqual(a.initial, sourceBefore); assert.equal(received.isDirty, true); assert(a.text('notice').includes('独立待审稿'));
  a.state.activeTabId = a.initial.id; assert.equal(await a.handoff.returnDraft(), false); assert.equal(a.action('return').length, 2);
});

test('pending review on the received copy also blocks returning and does not accept its changes', async () => {
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true })] });
  await a.handoff.open(); await a.select(); await a.handoff.receive();
  a.snapshots.get(a.current()).changes = [{ id: 'pending', decision: 'pending' }];
  assert.equal(await a.handoff.returnDraft(), false); assert.equal(a.action('return').length, 0); assert.equal(a.snapshots.get(a.current()).changes[0].decision, 'pending');
});

test('a return without a verified durable pending-review receipt cannot claim success or clear edits', async () => {
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true })], request: body => body.action === 'return' ? {
    ok: true, transfer_id: ID, retained: true, receipt: { return_id: body.return_id, receipt: 'f'.repeat(64), persisted: true, pending_review: false },
  } : null });
  await a.handoff.open(); await a.select(); await a.handoff.receive(); const copy = a.current(); copy.isDirty = true; copy.content = 'Not acknowledged';
  assert.equal(await a.handoff.returnDraft(), false); assert.equal(copy.isDirty, true); assert.equal(copy.content, 'Not acknowledged');
  assert(!a.text('notice').includes('独立待审稿')); assert.equal(a.action('return').length, 1);
});

test('after a fresh UI restart an unacknowledged frozen draft retries its original ID without reading or resending current content', async () => {
  const pending = [{ return_id: RETURN, path: '/private/retained/draft.md', acknowledged: false, retained: true }];
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true, pending_sends: pending })], review: { changes: [{ decision: 'pending' }] } });
  await a.handoff.open(); await a.select(); assert.equal(a.action('return').length, 0, 'restart/status must not automatically send');
  const button = a.nodes.get('handoff-sends').children[0].children[0]; assert(button); assert.equal(button.disabled, false);
  const before = clone(a.initial); await button.emit('click');
  assert.deepEqual(a.action('return')[0].body, { action: 'return', transfer_id: ID, return_id: RETURN });
  assert.deepEqual(a.initial, before); assert.equal(a.snapshots.get(a.initial).changes[0].decision, 'pending');
  assert.equal(a.nodes.get('handoff-sends').children[0].children.length, 0, 'acknowledged draft remains as a retained status, not another send action');
});

test('without explicit retained-return capability the panel reports the restart limitation and offers no new-ID workaround', async () => {
  const a = await fixture({ info: { retained_return_retry: false }, rows: [row('receiver', { local_confirmed: true, peer_confirmed: true, pending_sends: [{ return_id: RETURN, acknowledged: false, retained: true }] })] });
  await a.handoff.open(); await a.select();
  const line = a.nodes.get('handoff-sends').children[0]; assert.equal(line.children.length, 0); assert(line.textContent.includes('原编号重试'));
  assert.equal(a.action('return').length, 0);
});

test('failed retained replay keeps the old draft retryable without claiming delivery or creating an operation ID', async () => {
  const a = await fixture({ rows: [row('receiver', { local_confirmed: true, peer_confirmed: true, pending_sends: [{ return_id: RETURN, acknowledged: false, retained: true }] })], request: body => body.action === 'return' ? { ok: false, data: { ok: false, error_code: 'handoff_network_or_identity' } } : null });
  await a.handoff.open(); await a.select(); await a.nodes.get('handoff-sends').children[0].children[0].emit('click');
  await a.nodes.get('handoff-sends').children[0].children[0].emit('click');
  assert.equal(a.action('return').length, 2); assert(a.action('return').every(call => call.body.return_id === RETURN && !Object.hasOwn(call.body, 'content')));
  assert(!a.text('notice').includes('独立待审稿'));
});

test('returned candidates are never automatically opened or applied, and incomplete returns have no open button', async () => {
  const pending = [{ return_id: RETURN, path: CANDIDATE, pending_review: true, completion_pending: false }, { return_id: randomUUID(), path: null, pending_review: false, completion_pending: true }];
  const a = await fixture({ rows: [row('sender', { pending_returns: pending })] });
  await a.handoff.open(); await a.select(); await a.tick(); assert.equal(a.calls.filter(c => c.kind === 'open').length, 0);
  const lines = a.nodes.get('handoff-returns').children; assert.equal(lines[0].children.length, 1); assert.equal(lines[1].children.length, 0);
  const before = clone(a.initial); await lines[0].children[0].emit('click');
  const opened = a.calls.find(c => c.kind === 'open'); assert.equal(opened.path, CANDIDATE); assert.equal(opened.options.browserCopy, true);
  assert.deepEqual(a.initial, before); assert.equal(a.current()._mobileHandoffCandidate.pendingReview, true);
  assert(!lines[0].children[0].textContent.includes('private'));
});

test('late background status cannot undo a stop, and polling never blocks stop controls', async () => {
  const hold = barrier(); let held = false, delay = false;
  const a = await fixture({ rows: [row()], request: async (body, app) => {
    if (delay && !held && body.action === 'status' && body.transfer_id) { held = true; const old = clone(app.records.get(ID)); await hold.promise; return old; }
    return null;
  } });
  await a.handoff.open(); await a.select(); delay = true;
  const tick = a.tick(); await turn(); assert.equal(a.nodes.get('handoff-stop').disabled, false);
  assert.equal(await a.handoff.stop(), true); hold.resolve(); await tick; await turn();
  assert(a.text('status').includes('已停止')); assert.equal(a.action('receive').length, 0); assert.equal(a.action('return').length, 0);
  assert.equal(await a.handoff.resume(), true); assert.equal(a.initial.isDirty, true);
});

test('Chinese and English are real fallbacks; other locales use readable English without fake catalogs or raw keys', async () => {
  const en = await fixture({ language: 'en' }), ja = await fixture({ language: 'ja' }), zh = await fixture();
  assert.equal(en.text('title'), 'Device handoff'); assert.equal(ja.text('title'), en.text('title')); assert.equal(zh.text('title'), '设备接力');
  assert(![...ja.nodes.values()].some(node => node.textContent.includes('mobileHandoff.')));
});

test('an initial panel without history hides the selector and repeated notices while keeping both entry actions', async () => {
  for (const language of ['zh-CN', 'en']) {
    const a = await fixture({ language }); await a.handoff.open();
    for (const id of ['history', 'empty', 'retained']) assert.equal(a.nodes.get('handoff-' + id).hidden, true, language + ': ' + id);
    for (const id of ['create', 'join', 'refresh']) assert(a.text(id).length > 0);
    assert.equal(a.action('create').length, 0); assert.equal(a.action('join').length, 0);
    assert(a.text('intro').length <= (language === 'en' ? 50 : 18));
    assert(language === 'en' ? a.text('scope').includes('review drafts') && a.text('scope').includes('originals stay unchanged') : a.text('scope').includes('待审') && a.text('scope').includes('不覆盖原件'));
  }
});

test('retained handoffs reveal history and retain the full comparison and manual confirmation flow', async () => {
  const a = await fixture({ rows: [row()] }); await a.handoff.open();
  assert.equal(a.nodes.get('handoff-history').hidden, false);
  assert.equal(a.nodes.get('handoff-empty').hidden, false);
  assert.equal(a.nodes.get('handoff-retained').hidden, false);
  await a.select();
  assert.equal(a.nodes.get('handoff-empty').hidden, true); assert.equal(a.nodes.get('handoff-comparison').hidden, false);
  assert.equal(a.text('code'), row().verification_code);
  assert.equal(a.nodes.get('handoff-checked').checked, false); assert.equal(a.nodes.get('handoff-confirm').disabled, true);
  assert.equal(a.action('confirm').length, 0); assert.equal(a.action('receive').length, 0);
  await a.handoff.stop(); assert.equal(a.nodes.get('handoff-history').hidden, false); assert.equal(a.records.size, 1);
});

test('Chinese action names stay compact and accessible without shrinking touch targets or losing RTL code isolation', async () => {
  const a = await fixture();
  for (const id of ['title', 'create', 'join', 'refresh', 'confirm', 'receive', 'return', 'stop', 'resume', 'sends-title', 'returns-title', 'code-title']) {
    const count = Array.from(a.text(id)).length; assert(count >= 2 && count <= 4, id + ': ' + a.text(id));
  }
  assert.equal(a.nodes.get('handoff-close').getAttribute('aria-label'), '关闭接力');
  assert.match(html, /aria-describedby="handoff-intro handoff-scope"/);
  const css = fs.readFileSync(path.join(__dirname, '../assets/css/mobile-handoff.css'), 'utf8');
  assert.match(css, /\.handoff-comparison output\s*\{[^}]*direction: ltr; unicode-bidi: isolate/);
  assert.match(css, /\.handoff-head button\s*\{[^}]*min-width: 44px; min-height: 44px/);
  const rev = createHash('sha256').update(css).digest('hex').slice(0, 12);
  assert(html.includes('/assets/css/mobile-handoff.css?v=0.0.7&amp;rev=' + rev));
});

test('markup has one guarded sidebar entry, named controls and a modal without a new bottom bar', () => {
  assert.equal((html.match(/id="btn-mobile-handoff"/g) || []).length, 1);
  assert.match(html, /id="btn-mobile-handoff"[^>]*hidden[^>]*aria-haspopup="dialog"/);
  assert.match(html, /id="handoff-modal"[^>]*role="dialog"[^>]*aria-modal="true"[^>]*aria-labelledby="handoff-title"/);
  for (const id of ['handoff-transfers', 'handoff-join-input', 'handoff-invitation']) assert(html.includes(`for="${id}"`));
  assert.match(html, /<label class="handoff-check"><input id="handoff-checked"[^>]*><span data-handoff-text="check">/);
  assert(!source.includes("request('save'")); assert(!source.includes("action: 'resolve'"));
  const css = fs.readFileSync(path.join(__dirname, '../assets/css/mobile-handoff.css'), 'utf8');
  assert(!css.includes('min-height: 40px')); assert.match(css, /\.handoff-check\s*\{[^}]*min-height: 44px/); assert.match(css, /\.handoff-check input\s*\{[^}]*width: 18px/);
});

test('Join uses one persistent footer action while invitation content stays in the scrolling body', async () => {
  const a = await fixture(); await a.handoff.open();
  const button = a.nodes.get('handoff-join'), panel = a.nodes.get('handoff-join-panel'), input = a.nodes.get('handoff-join-input');
  assert.equal(button.hidden, true);
  panel.open = true; await panel.emit('toggle'); assert.equal(button.hidden, false); assert.equal(button.disabled, true);
  input.value = inviteText(); input.focus(); await input.emit('input'); assert.equal(button.disabled, false);
  panel.open = false; await panel.emit('toggle'); assert.equal(button.hidden, true); assert.equal(input.value, inviteText());
  panel.open = true; await panel.emit('toggle'); assert.equal(button.hidden, false); assert.equal(a.document.activeElement, input);
  const modal = html.slice(html.indexOf('<div id="handoff-modal"'), html.indexOf('<div id="url-modal"'));
  assert.equal((modal.match(/id="handoff-join"/g) || []).length, 1);
  assert.match(modal, /<footer class="handoff-footer">[\s\S]*id="handoff-join"[\s\S]*<\/footer>/);
  const css = fs.readFileSync(path.join(__dirname, '../assets/css/mobile-handoff.css'), 'utf8');
  assert.match(css, /\.handoff-body\s*\{[^}]*flex: 1 1 auto;[^}]*overflow: auto;[^}]*min-height: 0/);
  assert.match(css, /\.handoff-head, \.handoff-footer\s*\{[^}]*flex: none/);
  assert.match(css, /@media \(max-width: 540px\)[\s\S]*:is\(textarea, select\)\s*\{\s*font-size: max\(16px, 1rem\)/);
});

test('visible viewport resize and pan fit the handoff overlay without touching focused composing input', async () => {
  const a = await fixture({ viewport: { width: 375, height: 700, offsetTop: 0, offsetLeft: 0 } }); await a.handoff.open();
  const modal = a.nodes.get('handoff-modal'), input = a.nodes.get('handoff-join-input');
  const panel = a.nodes.get('handoff-join-panel'); panel.open = true; await panel.emit('toggle');
  input.value = 'READMD1:中文正在输入'; input.selectionStart = 9; input.selectionEnd = 13; input.focus();
  await input.emit('compositionstart'); await input.emit('input', { isComposing: true });
  const before = a.calls.length;
  a.viewportEvent('resize', { height: 358 }); a.viewportEvent('scroll', { offsetTop: 121 });
  assert.equal(a.frames.size, 1, 'keyboard resize and native panning share one layout frame'); await a.frame();
  assert.equal(modal.style.getPropertyValue('--handoff-viewport-width'), '375px');
  assert.equal(modal.style.getPropertyValue('--handoff-viewport-height'), '358px');
  assert.equal(modal.style.getPropertyValue('--handoff-viewport-top'), '121px');
  assert.equal(modal.style.getPropertyValue('--handoff-viewport-left'), '0px');
  assert.equal(a.document.activeElement, input); assert.equal(input.value, 'READMD1:中文正在输入');
  assert.equal(input.selectionStart, 9); assert.equal(input.selectionEnd, 13); assert.equal(a.calls.length, before);
  assert.equal(a.nodes.get('handoff-join').hidden, false);
  await input.emit('compositionend');
});

test('keyboard dismissal, rotation and pinch panning use the latest viewport without disabling zoom', async () => {
  const a = await fixture({ viewport: { width: 375, height: 358, offsetTop: 121, offsetLeft: 0 } }); await a.handoff.open();
  const style = a.nodes.get('handoff-modal').style;
  a.viewportEvent('resize', { width: 281.25, height: 260, scale: 1.333 }); a.viewportEvent('scroll', { offsetLeft: 30.5 }); await a.frame();
  assert.equal(style.getPropertyValue('--handoff-viewport-width'), '281.25px'); assert.equal(style.getPropertyValue('--handoff-viewport-left'), '30.5px');
  a.viewportEvent('resize', { width: 812, height: 375, offsetTop: 0, offsetLeft: 0, scale: 1 }); await a.frame();
  assert.equal(style.getPropertyValue('--handoff-viewport-width'), '812px'); assert.equal(style.getPropertyValue('--handoff-viewport-height'), '375px');
  a.viewportEvent('resize', { width: 375, height: 700 }); await a.frame();
  assert.equal(style.getPropertyValue('--handoff-viewport-height'), '700px'); assert.equal(style.getPropertyValue('--handoff-viewport-top'), '0px');
  assert.match(html, /name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover"/);
});

test('invalid viewport samples cannot collapse the panel, and rubber-band offsets stay on screen', async () => {
  const a = await fixture({ viewport: { width: 375, height: 358, offsetTop: 0, offsetLeft: 0 } }); await a.handoff.open();
  const style = a.nodes.get('handoff-modal').style;
  for (const height of [0, -1, NaN, Infinity]) { a.viewportEvent('resize', { height }); await a.frame(); assert.equal(style.getPropertyValue('--handoff-viewport-height'), '358px'); }
  a.viewportEvent('scroll', { height: 358, offsetTop: -12, offsetLeft: -2 }); await a.frame();
  assert.equal(style.getPropertyValue('--handoff-viewport-top'), '0px'); assert.equal(style.getPropertyValue('--handoff-viewport-left'), '0px');
});

test('closing cancels pending viewport work and reopening samples fresh bounds without global style changes', async () => {
  const a = await fixture({ viewport: { width: 375, height: 700, offsetTop: 0, offsetLeft: 0 } }); await a.handoff.open();
  const style = a.nodes.get('handoff-modal').style;
  a.viewportEvent('resize', { height: 358 }); assert.equal(a.frames.size, 1);
  a.handoff.close(); assert.equal(a.frames.size, 0); await a.frame();
  assert.equal(style.getPropertyValue('--handoff-viewport-height'), '700px');
  a.viewportEvent('scroll', { height: 500, offsetTop: 20 }); assert.equal(a.frames.size, 0);
  await a.handoff.open(); assert.equal(style.getPropertyValue('--handoff-viewport-height'), '500px'); assert.equal(style.getPropertyValue('--handoff-viewport-top'), '20px');
  assert.equal(a.nodes.get('btn-mobile-handoff').style.getPropertyValue('--handoff-viewport-height'), '');
});

test('desktop without VisualViewport retains CSS fallback and can connect using the same footer button', async () => {
  const a = await fixture({ language: 'en' }); await a.handoff.open();
  a.windowEvent('resize'); await a.frame();
  assert.equal(a.nodes.get('handoff-modal').style.getPropertyValue('--handoff-viewport-height'), '');
  const panel = a.nodes.get('handoff-join-panel'), input = a.nodes.get('handoff-join-input');
  panel.open = true; await panel.emit('toggle'); input.value = inviteText(); await input.emit('input');
  assert.equal(a.nodes.get('handoff-join').hidden, false); assert.equal(a.nodes.get('handoff-join').disabled, false);
  await a.nodes.get('handoff-join').emit('click', { isTrusted: true }); assert.equal(a.action('join').length, 1); assert.equal(input.value, inviteText());
  assert.equal(a.nodes.get('handoff-join').hidden, true); assert.equal(a.nodes.get('handoff-join').textContent, 'Connect');
});

test('keyboard resize during a pending Connect neither repeats the request nor replaces invitation input early', async () => {
  const gate = barrier(), a = await fixture({ viewport: { width: 375, height: 700, offsetTop: 0, offsetLeft: 0 },
    request: async body => { if (body.action === 'join') await gate.promise; } }); await a.handoff.open();
  const panel = a.nodes.get('handoff-join-panel'), input = a.nodes.get('handoff-join-input');
  panel.open = true; await panel.emit('toggle'); input.value = inviteText(); input.focus(); await input.emit('input');
  const connecting = a.nodes.get('handoff-join').emit('click', { isTrusted: true });
  assert.equal(input.blurCount, 1, 'keyboard dismissal occurs synchronously in the click handler');
  while (!a.action('join').length) await turn();
  a.viewportEvent('resize', { height: 358 }); await a.frame();
  assert.equal(a.nodes.get('handoff-join').disabled, true); assert.equal(a.action('join').length, 1);
  assert.equal(input.value, inviteText()); assert.notEqual(a.document.activeElement, input);
  gate.resolve(); await connecting; assert.equal(a.action('join').length, 1); assert.equal(input.value, inviteText());
});

for (const peerConfirmed of [false, true]) test(`successful focused Join reveals the code without approving it when peer confirmation is ${peerConfirmed}`, async () => {
  const a = await fixture({ joined: { peer_confirmed: peerConfirmed } }); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), panel = a.nodes.get('handoff-join-panel'), comparison = a.nodes.get('handoff-comparison');
  panel.open = true; await panel.emit('toggle'); input.value = inviteText(); input.focus(); await input.emit('input');
  assert.equal(await a.nodes.get('handoff-join').emit('click', { isTrusted: true }), true);
  assert.equal(input.blurCount, 1); assert.equal(input.value, inviteText()); assert.equal(panel.open, false);
  assert.equal(a.document.activeElement, comparison); assert.equal(comparison.hidden, false);
  assert.deepEqual(comparison.scrolls, [{ block: 'start', inline: 'nearest', behavior: 'auto' }]);
  assert.equal(a.nodes.get('handoff-checked').checked, false); assert.equal(a.nodes.get('handoff-confirm').disabled, true);
  assert.equal(a.nodes.get('handoff-receive').disabled, true); assert.equal(a.action('confirm').length, 0); assert.equal(a.action('receive').length, 0);
  a.nodes.get('handoff-checked').checked = true; await a.nodes.get('handoff-checked').emit('change');
  assert.equal(a.nodes.get('handoff-confirm').disabled, false); assert.equal(await a.handoff.confirm(), true);
  assert.equal(a.action('confirm').length, 1); assert.equal(a.action('confirm')[0].body.verification_code, a.text('code'));
  assert.equal(a.nodes.get('handoff-receive').disabled, !peerConfirmed); assert.equal(a.action('receive').length, 0);
  assert.match(html, /id="handoff-comparison"[^>]*tabindex="-1"/);
});

test('a successful Join may move focus from the same Connect control to the code without touching approvals', async () => {
  const a = await fixture(); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), button = a.nodes.get('handoff-join');
  a.nodes.get('handoff-join-panel').open = true; await a.nodes.get('handoff-join-panel').emit('toggle');
  input.value = inviteText(); await input.emit('input'); button.focus();
  assert.equal(await button.emit('click', { isTrusted: true }), true);
  assert.equal(a.document.activeElement, a.nodes.get('handoff-comparison')); assert.equal(button.blurCount, 1);
  assert.equal(a.action('confirm').length, 0); assert.equal(a.nodes.get('handoff-checked').checked, false);
});

for (const mode of ['invalid invitation', 'network failure', 'invalid response']) test(`Join ${mode} retains editable invitation content after click dismisses the keyboard`, async () => {
  const a = await fixture({ request: body => body.action === 'join' && mode !== 'invalid invitation'
    ? mode === 'network failure' ? { ok: false, data: { ok: false, error_code: 'handoff_network_or_identity' } } : { data: { ok: true, protocol: 'untrusted' } } : null });
  await a.handoff.open(); const input = a.nodes.get('handoff-join-input'), panel = a.nodes.get('handoff-join-panel');
  panel.open = true; await panel.emit('toggle'); input.value = mode === 'invalid invitation' ? 'READMD1:invalid' : inviteText();
  const before = input.value; input.selectionStart = 3; input.selectionEnd = 8; input.focus();
  assert.equal(await a.nodes.get('handoff-join').emit('click', { isTrusted: true }), false);
  assert.notEqual(a.document.activeElement, input); assert.equal(input.blurCount, 1);
  assert.equal(input.value, before); assert.equal(input.selectionStart, 3); assert.equal(input.selectionEnd, 8); assert.equal(panel.open, true);
  assert.equal(a.nodes.get('handoff-comparison').focusCount, 0); assert.equal(a.nodes.get('handoff-comparison').scrolls.length, 0);
  input.focus(); assert.equal(a.document.activeElement, input); input.value = 'a corrected invitation'; await input.emit('input');
  assert.equal(input.value, 'a corrected invitation'); assert.equal(a.nodes.get('handoff-join').disabled, false);
});

for (const stage of ['started during request', 'completed during request']) test(`successful Join does not interrupt IME ${stage} or defer a later focus jump`, async () => {
  const gate = barrier(), a = await fixture({ request: async body => { if (body.action === 'join') await gate.promise; } }); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), panel = a.nodes.get('handoff-join-panel');
  panel.open = true; await panel.emit('toggle'); input.value = inviteText(); input.focus(); await input.emit('input');
  const connecting = a.nodes.get('handoff-join').emit('click', { isTrusted: true }); while (!a.action('join').length) await turn();
  input.focus(); await input.emit('compositionstart');
  if (stage === 'completed during request') await input.emit('compositionend');
  gate.resolve(); assert.equal(await connecting, true);
  assert.equal(a.document.activeElement, input); assert.equal(input.blurCount, 1); assert.equal(input.value, inviteText()); assert.equal(panel.open, true);
  assert.equal(a.nodes.get('handoff-comparison').scrolls.length, 0); assert.equal(a.nodes.get('handoff-checked').checked, false);
  await input.emit('compositionend'); await a.frame();
  assert.equal(a.document.activeElement, input); assert.equal(a.nodes.get('handoff-comparison').focusCount, 0);
});

test('clicking Connect during IME composition neither blurs nor sends, and finishing composition never triggers a delayed action', async () => {
  const a = await fixture(); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), button = a.nodes.get('handoff-join');
  input.value = inviteText(); input.focus(); await input.emit('compositionstart');
  assert.equal(await button.emit('click', { isTrusted: true }), false);
  assert.equal(input.blurCount, 0); assert.equal(a.document.activeElement, input); assert.equal(a.action('join').length, 0); assert.equal(input.value, inviteText());
  await input.emit('compositionend'); await a.frame(); assert.equal(input.blurCount, 0); assert.equal(a.action('join').length, 0);
  assert.equal(await button.emit('click', { isTrusted: true }), true); assert.equal(input.blurCount, 1); assert.equal(a.action('join').length, 1);
});

for (const changed of ['different focus', 'focus away and back', 'new input', 'closed and reopened']) test(`late successful Join respects ${changed}`, async () => {
  const gate = barrier(), a = await fixture({ request: async body => { if (body.action === 'join') await gate.promise; } }); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), close = a.nodes.get('handoff-close'), panel = a.nodes.get('handoff-join-panel');
  panel.open = true; await panel.emit('toggle'); input.value = inviteText(); input.focus(); await input.emit('input');
  const connecting = a.nodes.get('handoff-join').emit('click', { isTrusted: true }); while (!a.action('join').length) await turn();
  if (changed.includes('focus')) { close.focus(); if (changed === 'focus away and back') input.focus(); }
  if (changed === 'new input') { input.focus(); input.value = 'a newer invitation draft'; await input.emit('input'); }
  if (changed === 'closed and reopened') { a.handoff.close(); await a.handoff.open(); input.focus(); }
  const focus = a.document.activeElement, value = input.value, blurs = input.blurCount;
  gate.resolve(); assert.equal(await connecting, true);
  assert.equal(a.document.activeElement, focus); assert.equal(input.blurCount, blurs); assert.equal(input.value, value); assert.equal(panel.open, true);
  assert.equal(a.nodes.get('handoff-comparison').focusCount, 0); assert.equal(a.nodes.get('handoff-comparison').scrolls.length, 0);
  assert.equal(a.action('join').length, 1); assert.equal(a.action('confirm').length, 0);
});

test('a success-looking Join without an available comparison never closes the input step', async () => {
  const a = await fixture({ joined: { verification_code: '', peer_fingerprint: '' } }); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), panel = a.nodes.get('handoff-join-panel');
  panel.open = true; await panel.emit('toggle'); input.value = inviteText(); input.focus();
  assert.equal(await a.nodes.get('handoff-join').emit('click', { isTrusted: true }), true);
  assert.notEqual(a.document.activeElement, input); assert.equal(input.value, inviteText()); assert.equal(input.blurCount, 1); assert.equal(panel.open, true);
  assert.equal(a.nodes.get('handoff-comparison').hidden, true); assert.equal(a.nodes.get('handoff-comparison').focusCount, 0);
});

test('trusted Connect dismisses synchronously and parks dialog focus before busy rendering or network completion', async () => {
  const gate = barrier(), a = await fixture({ request: async (body, app) => {
    if (body.action !== 'join') return;
    assert.equal(app.document.activeElement, app.nodes.get('handoff-modal'));
    assert.equal(app.nodes.get('handoff-join-input').blurCount, 1);
    assert.equal(app.nodes.get('handoff-join-input').value, inviteText());
    await gate.promise;
  } }); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'); input.value = inviteText(); input.focus();
  const connecting = a.nodes.get('handoff-join').emit('click', { isTrusted: true });
  assert.equal(input.blurCount, 1); assert.equal(a.document.activeElement, a.nodes.get('handoff-modal'));
  await a.frame(); assert.equal(a.document.activeElement, a.nodes.get('handoff-modal'));
  gate.resolve(); assert.equal(await connecting, true); assert.equal(a.document.activeElement, a.nodes.get('handoff-comparison'));
  assert.equal(input.value, inviteText()); assert.match(html, /id="handoff-modal"[^>]*tabindex="-1"/);
});

for (const via of ['public API', 'synthetic click']) test(`${via} cannot claim the actual Connect gesture or move invitation focus`, async () => {
  const a = await fixture(); await a.handoff.open(); const input = a.nodes.get('handoff-join-input');
  input.value = inviteText(); input.focus();
  assert.equal(await (via === 'public API' ? a.handoff.join() : a.nodes.get('handoff-join').emit('click')), true);
  assert.equal(input.blurCount, 0); assert.equal(a.document.activeElement, input); assert.equal(input.value, inviteText());
  assert.equal(a.nodes.get('handoff-comparison').focusCount, 0); assert.equal(a.action('confirm').length, 0);
});

test('another Connect while busy does not dismiss a newly focused input or replay the request', async () => {
  const gate = barrier(), a = await fixture({ request: async body => { if (body.action === 'join') await gate.promise; } }); await a.handoff.open();
  const input = a.nodes.get('handoff-join-input'), button = a.nodes.get('handoff-join'); input.value = inviteText(); input.focus();
  const connecting = button.emit('click', { isTrusted: true }); while (!a.action('join').length) await turn();
  input.focus(); input.value = 'a newer invitation'; await input.emit('input');
  assert.equal(await button.emit('click', { isTrusted: true }), false); assert.equal(input.blurCount, 1);
  assert.equal(a.document.activeElement, input); assert.equal(a.action('join').length, 1);
  gate.resolve(); assert.equal(await connecting, true);
  assert.equal(input.value, 'a newer invitation'); assert.equal(a.document.activeElement, input);
});
