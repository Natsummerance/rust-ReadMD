// Production provenance chrome only; no native permission or SAF/device claim.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';

const source = fs.readFileSync(new URL('../../assets/js/core/tabs.js', import.meta.url), 'utf8');
const helper = source.slice(source.indexOf('// Display provenance only.'), source.indexOf('\nfunction getActiveTab('));

test('mobile copy notice remains outside the editor and clears for originals and home', () => {
  const nodes = new Map(), state = { mode: 'file' }, window = { READMD_MOBILE: true, i18n: { currentLang: 'zh-CN' } };
  const column = { children: [], prepend(node) { node.parentNode = this; if (!this.children.includes(node)) this.children.unshift(node); } }; nodes.set('document-column', column);
  const currentNotice = () => column.children.find(node => node.id === 'document-copy-notice');
  const context = vm.createContext({ window, state, $: id => nodes.get(id), document: {
    createElement() { return { style: {}, setAttribute(key, value) { this[key] = value; }, remove() {
      if (this.parentNode) { this.parentNode.children.splice(this.parentNode.children.indexOf(this), 1); this.parentNode = null; }
    } }; }
  } });
  vm.runInContext(helper, context);
  const copy = { browserCopy: true, path: '/arbitrary/not-inferred.md' };
  window.ReadMDFileCopy.notice(copy);
  const notice = currentNotice();
  assert.equal(notice.role, 'status'); assert.match(notice.textContent, /应用内副本.*保存只修改此副本.*不会写回原文件/);
  state.editing = true; window.ReadMDFileCopy.notice(copy);
  assert.equal(currentNotice(), notice, 'editing keeps the same visible provenance notice');
  window.ReadMDFileCopy.notice({ browserCopy: false, path: '/data/user/0/org.readmd.mobile/files/readmd/documents/imports/original.md' });
  assert.equal(currentNotice(), undefined, 'a pathname never classifies an original as a copy');
  window.ReadMDFileCopy.notice(copy); state.mode = 'welcome'; window.ReadMDFileCopy.notice(copy);
  assert.equal(currentNotice(), undefined);
  window.i18n.currentLang = 'en';
  assert.equal(window.ReadMDFileCopy.title('notes.md', true), 'notes.md (App copy)');
  assert.equal(window.ReadMDFileCopy.title('notes.md', false), 'notes.md');
  window.READMD_ANDROID = true;
  const unknown = { browserCopy: false, copyOriginStatus: 'unknown', path: '/anything.md' };
  state.mode = 'file'; window.ReadMDFileCopy.notice(unknown);
  assert.match(currentNotice().textContent, /Origin unconfirmed.*currently open file/);
  assert.match(window.ReadMDFileCopy.title('notes.md', false, 'unknown'), /Origin unconfirmed/);
  window.i18n.currentLang = 'zh-CN'; window.ReadMDFileCopy.notice(unknown);
  assert.match(currentNotice().textContent, /来源未确认.*保存仅写入当前打开的文件/);
});

test('a Markdown heading sharing the notice ID is never edited, adopted or removed', () => {
  const heading = { id: 'document-copy-notice', textContent: 'Unrelated source heading', removed: false,
    remove() { this.removed = true; } };
  const column = { children: [], prepend(node) { node.parentNode = this; this.children.unshift(node); } };
  const window = { READMD_MOBILE: true, i18n: { currentLang: 'zh-CN' } }, state = { mode: 'file' };
  vm.runInContext(helper, vm.createContext({ window, state,
    $: id => id === 'document-copy-notice' ? heading : id === 'document-column' ? column : null,
    document: { createElement: () => ({ style: {}, setAttribute() {}, remove() {
      this.parentNode.children.splice(this.parentNode.children.indexOf(this), 1); this.parentNode = null;
    } }) } }));
  window.ReadMDFileCopy.notice({ browserCopy: false });
  assert.equal(heading.removed, false, 'opening an original preserves the colliding source heading');
  window.ReadMDFileCopy.notice({ browserCopy: true });
  assert.equal(column.children.length, 1); assert.notEqual(column.children[0], heading);
  assert.equal(heading.textContent, 'Unrelated source heading');
  window.i18n.currentLang = 'en'; window.ReadMDFileCopy.notice({ browserCopy: true });
  assert.match(column.children[0].textContent, /App copy: saving changes only this copy/);
  window.ReadMDFileCopy.notice(null);
  assert.equal(column.children.length, 0); assert.equal(heading.removed, false);
  assert.equal(heading.textContent, 'Unrelated source heading');
});
