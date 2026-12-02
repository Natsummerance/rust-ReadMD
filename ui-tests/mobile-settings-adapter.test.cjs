'use strict';
// Production preferences adapter with deterministic HTTP/DOM doubles.
// These checks cover frontend ordering and acknowledgements, not native I/O.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const source = fs.readFileSync(path.join(__dirname, '../assets/js/core/settings.js'), 'utf8');
const clone = value => JSON.parse(JSON.stringify(value));
const response = value => ({ ok: true, json: async () => clone(value) });
const turn = () => new Promise(resolve => setImmediate(resolve));
function deferred() { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; }

function fixture({ holdRead = null, holdWrite = null } = {}) {
  const state = { theme: 'auto', fontSize: 100, lineWidth: 860, aiPanelWidth: 432, autoReload: true,
    pvLayout: 'right', pvSync: true, closeToTray: true, pvSplitX: 50, pvSplitY: 46,
    readingFont: 'sans', readingWidth: 'normal', readingLeading: 'normal', readingHeadingColor: 'default', readingBoldColor: 'default',
    session: { private: 'local session' }, file: '/private/local-document.md' };
  const server = { theme: 'sepia', fontSize: 160, readingWidth: 'wide', readingBoldColor: 'blue',
    session: { private: 'server session' }, file: '/private/server-document.md' };
  const writes = [], toasts = [];
  const service = { invalidReceipt: false, active: 0, maxActive: 0, localWrites: 0 };
  const context = vm.createContext({ state, hasPy: false,
    window: { READMD_MOBILE: true, READMD_ENGINE: 'rust', i18n: { t: (key, params) => key + (params ? JSON.stringify(params) : '') }, addEventListener() {} },
    document: { body: { dataset: {}, style: { setProperty() {} } } }, $: () => null,
    apiMessage: data => data.error_code, showToast: value => toasts.push(value),
    localStorage: { getItem: () => '{"theme":"dark"}', setItem() { service.localWrites++; } },
    async apiFetch(url, options) {
      assert.equal(url, '/api/settings');
      if (!options.method) return holdRead ? holdRead.promise : response(server);
      assert.equal(options.method, 'POST'); assert.equal(options.headers['Content-Type'], 'application/json');
      const patch = JSON.parse(options.body); writes.push(patch);
      service.maxActive = Math.max(service.maxActive, ++service.active);
      try {
        if (holdWrite && writes.length === 1) { holdWrite.entered.resolve(); await holdWrite.release.promise; }
        if (service.invalidReceipt) return response({ ok: true, persisted: false, settings: { ...server, ...patch }, error: '/private/provider-error' });
        Object.assign(server, patch);
        return response({ ok: true, persisted: true, settings: server });
      } finally { service.active--; }
    },
  });
  vm.runInContext(source, context);
  return { context, state, server, writes, toasts, service };
}

test('mobile settings: a late GET keeps the new local choice and loads untouched preferences', { timeout: 2000 }, async () => {
  const read = deferred(), app = fixture({ holdRead: read });
  const loading = app.context.loadSettings();
  app.state.fontSize = 140;
  const saving = app.context.saveSettings();
  await turn(); assert.equal(app.writes.length, 0, 'the write waits for the pending read');
  read.resolve(response(app.server)); await loading;
  assert.equal(app.state.fontSize, 140); assert.equal(app.state.theme, 'sepia'); assert.equal(app.state.readingWidth, 'wide');
  assert.equal(await saving, true); assert.deepEqual(app.writes, [{ fontSize: 140 }]);
  assert.equal(app.server.theme, 'sepia'); assert.equal(app.server.readingWidth, 'wide');
});

test('mobile settings: saves run serially and the latest choice remains on the server', { timeout: 2000 }, async () => {
  const hold = { entered: deferred(), release: deferred() }, app = fixture({ holdWrite: hold });
  await app.context.loadSettings();
  app.state.fontSize = 130; const first = app.context.saveSettings(); await hold.entered.promise;
  app.state.fontSize = 140; const second = app.context.saveSettings(); await turn();
  assert.deepEqual(app.writes, [{ fontSize: 130 }]); assert.equal(app.service.maxActive, 1);
  hold.release.resolve(); assert.equal(await first, true); assert.equal(await second, true);
  assert.deepEqual(app.writes, [{ fontSize: 130 }, { fontSize: 140 }]);
  assert.equal(app.service.maxActive, 1); assert.equal(app.server.fontSize, 140); assert.equal(app.state.fontSize, 140);
});

test('mobile settings: an unpersisted receipt fails and keeps the choice available for an explicit retry', { timeout: 2000 }, async () => {
  const app = fixture(); await app.context.loadSettings();
  app.service.invalidReceipt = true; app.state.readingHeadingColor = 'purple';
  assert.equal(await app.context.saveSettings(), false); assert.equal(app.state.readingHeadingColor, 'purple');
  assert.ok(app.toasts.some(value => value.includes('settings_response_invalid')));
  assert.ok(app.toasts.every(value => !value.includes('/private/'))); assert.equal(app.service.localWrites, 0);
  app.service.invalidReceipt = false;
  assert.equal(await app.context.saveSettings(), true);
  assert.deepEqual(app.writes, [{ readingHeadingColor: 'purple' }, { readingHeadingColor: 'purple' }]);
  assert.equal(app.server.readingHeadingColor, 'purple');
});

test('mobile settings: only changed allowlisted preferences cross the API boundary', { timeout: 2000 }, async () => {
  const app = fixture(), originalSession = clone(app.state.session), originalPath = app.state.file;
  await app.context.loadSettings();
  assert.deepEqual(app.state.session, originalSession); assert.equal(app.state.file, originalPath);
  assert.equal(app.state.readingBoldColor, 'blue');
  app.state.readingFont = 'serif'; app.state.readingHeadingColor = 'url(/private/color)';
  app.state.session = { private: 'edited session' }; app.state.file = '/private/new-document.md';
  assert.equal(await app.context.saveSettings(), true);
  assert.deepEqual(app.writes, [{ readingFont: 'serif' }]); assert.equal(app.service.localWrites, 0);
  assert.ok(!JSON.stringify(app.writes).includes('/private/'));
});
