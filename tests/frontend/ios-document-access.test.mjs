// Offline: node --test tests/frontend/ios-document-access.test.mjs
// Exercises the shipped JS lease helper and real close functions with a native
// bridge mock. iOS bookmark resolution and provider access still need native QA.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const source = fs.readFileSync(new URL('../../assets/js/core/tabs.js', import.meta.url), 'utf8');
const helper = source.slice(source.indexOf('window.ReadMDDocumentAccess ='), source.indexOf('\nfunction getActiveTab'));
const closers = source.slice(source.indexOf('async function closeTab(tabId,'), source.indexOf('/* Persist the open page set'));
assert(helper && closers, 'production document-access code must be present');

function model({ acknowledged = true, native = true } = {}) {
  const counts = new Map(), state = { tabs: [], activeTabId: null, editing: false };
  const bridge = { async postMessage({ action, path }) {
    const count = counts.get(path) || 0;
    if (action === 'retain') { counts.set(path, count + 1); return path; }
    assert.equal(action, 'release');
    assert(count > 0, `unbalanced release for ${path}`);
    counts.set(path, count - 1);
  } };
  const window = {
    i18n: { t: key => key },
    ReadMDSession: { busy: () => false, async closeTabs(_tabs, apply) {
      if (acknowledged) apply();
      return acknowledged;
    } },
    ReadMDCollaborationShare: { async detach() {} },
    ...(native ? { webkit: { messageHandlers: { readmdDocumentAccess: bridge } } } : {})
  };
  const context = vm.createContext({ window, state, console, document: { activeElement: null }, Element: class {},
    getActiveTab: () => state.tabs.find(tab => tab.id === state.activeTabId),
    exitEdit() {}, resetHome() {}, syncStateFromActiveTab() {}, renderTabsBar() {}, focusVisibleTab() {},
    async renderActiveTab() {}, showToast() {} });
  vm.runInContext(helper + '\n' + closers, context);
  const access = window.ReadMDDocumentAccess;
  async function tab(id, path) {
    const item = { id, path, content: id, isDirty: false };
    const lease = await access.acquire(path);
    lease.attach(item);
    await lease.release();
    state.tabs.push(item);
    state.activeTabId ||= id;
    return item;
  }
  return { counts, state, access, context, tab, bridge };
}

test('refreshing an existing tab does not accumulate native references', async () => {
  const { access, counts, tab } = model();
  const item = await tab('first', '/first.md');
  const refresh = await access.acquire(item.path);
  refresh.attach(item);
  await refresh.release();
  await refresh.release();
  assert.equal(counts.get(item.path), 1);
});

test('closing one of two tabs for the same path retains access until the last closes', async () => {
  const { context, counts, state, tab } = model();
  await tab('first', '/shared.md'); await tab('second', '/shared.md');
  await context.closeTab('first', true);
  assert.equal(counts.get('/shared.md'), 1);
  assert.equal(state.tabs.length, 1);
  await context.closeTab('second', true);
  assert.equal(counts.get('/shared.md'), 0);
  assert.equal(state.tabs.length, 0);
});

test('closing other tabs releases the removed references and preserves the kept path', async () => {
  const { context, counts, state, tab } = model();
  await tab('keep', '/shared.md'); await tab('same', '/shared.md'); await tab('other', '/other.md');
  await context.closeOtherTabs('keep');
  assert.equal(state.tabs.length, 1);
  assert.equal(state.tabs[0].id, 'keep');
  assert.equal(counts.get('/shared.md'), 1);
  assert.equal(counts.get('/other.md'), 0);
});

test('closing all tabs releases every adopted reference', async () => {
  const { context, counts, state, tab } = model();
  await tab('first', '/first.md'); await tab('second', '/second.md');
  await context.closeAllTabs();
  assert.equal(state.tabs.length, 0);
  assert.equal(counts.get('/first.md'), 0);
  assert.equal(counts.get('/second.md'), 0);
});

for (const [label, action] of [
  ['one tab', context => context.closeTab('first', true)],
  ['other tabs', context => context.closeOtherTabs('first')],
  ['all tabs', context => context.closeAllTabs()]
]) test(`a refused durable close of ${label} preserves every native reference`, async () => {
  const { context, counts, state, tab } = model({ acknowledged: false });
  await tab('first', '/first.md'); await tab('second', '/second.md');
  await action(context);
  assert.equal(state.tabs.length, 2);
  assert.equal(counts.get('/first.md'), 1);
  assert.equal(counts.get('/second.md'), 1);
});

test('failed reads or an interrupted restore release temporary references without adopting tabs', async () => {
  const { access, counts } = model();
  const leases = await Promise.all(['/first.md', '/second.md'].map(path => access.acquire(path)));
  await Promise.all(leases.map(lease => lease.release()));
  assert.equal(counts.get('/first.md'), 0);
  assert.equal(counts.get('/second.md'), 0);
});

test('picker temporary access transfers to the visible tab and is released after opening', async () => {
  const { access, bridge, counts, tab } = model();
  // Native selection holds one temporary reference before returning its path.
  const path = await bridge.postMessage({ action: 'retain', path: '/picked.md' });
  const item = await tab('picked', path);
  await access.releaseSelection(path);
  assert.equal(counts.get(path), 1);
  await access.releaseTabs([item]);
  assert.equal(counts.get(path), 0);
});

test('desktop browsers continue without a native document-access bridge', async () => {
  const { context, state, tab } = model({ native: false });
  await tab('first', '/first.md');
  await context.closeAllTabs();
  assert.equal(state.tabs.length, 0);
});
