'use strict';
/* ============================================================
   ReadMD Core - History, Welcome & Auto Reload
   ============================================================ */

/* ---------------- 最近文件与历史记录 ---------------- */

async function getRecentEntries() {
  if (window.READMD_ENGINE !== 'rust' && hasPy && py.get_recent) {
    try { return await py.get_recent() || []; } catch (e) { return []; }
  }
  try {
    const r = await apiFetch('/api/recent/status');
    if (r && r.ok) {
      const data = await r.json();
      if (data && Array.isArray(data.items)) return data.items.map(it => window.READMD_MOBILE && it.absPath ? it.absPath : it.path);
    }
  } catch (e) { /* ignore */ }
  return [];
}

async function removeRecent(path) {
  if (!path) return false;
  try {
    if (window.READMD_ENGINE !== 'rust' && hasPy && py.remove_recent) {
      if ((await py.remove_recent(path)) === false) return false;
    } else {
      const response = await apiFetch('/api/recent/remove', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path })
      });
      if (!response.ok || !(await response.json()).ok) return false;
    }
  } catch (_) { return false; }
  await animateRecentExit(row => row.dataset.recentPath === path);
  await refreshRecent({ slide: true });
  return true;
}

function recentMotionAllowed() {
  return typeof Element.prototype.animate === 'function' &&
    !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

async function animateRecentExit(choose) {
  if (!recentMotionAllowed()) return;
  const animations = [];
  for (const id of ['side-recent-list', 'recent-list', 'history-list']) {
    const list = $(id);
    if (!list?.getClientRects().length) continue;
    const rows = [...list.querySelectorAll('.recent-item')].filter(choose);
    rows.forEach((row, index) => {
      animations.push(row.animate(
        [{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateY(-5px) scale(.985)' }],
        { duration: 135, delay: Math.min(index, 5) * 14, easing: 'ease-in', fill: 'forwards' }
      ));
    });
  }
  await Promise.allSettled(animations.map(animation => animation.finished));
}

async function checkRecentStatus(paths) {
  if (hasPy && py.check_recent_status) {
    try {
      const res = await py.check_recent_status(paths);
      if (res && res.ok && Array.isArray(res.items)) return res.items;
    } catch (e) { /* ignore */ }
  }
  try {
    const res = await apiFetch('/api/recent/status', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ paths })
    });
    if (res && res.ok) {
      const data = await res.json();
      if (data && Array.isArray(data.items)) return data.items;
    }
  } catch (e) { /* ignore */ }
  return (paths || []).map(p => ({
    path: p,
    status: 'unknown',
    resolved_path: p,
    name: String(p).split(/[\\/]/).pop() || p,
    dir: String(p).slice(0, String(p).length - (String(p).split(/[\\/]/).pop() || p).length).replace(/[\\/]+$/, '') || ''
  }));
}

function renderRecentList(list, rec, onOpen, slide = false) {
  if (!list) return;
  const oldRows = [...list.querySelectorAll('.recent-item')];
  const motion = slide && recentMotionAllowed() && list.getClientRects().length;
  const first = new Map(motion ? oldRows.map(row => [row.dataset.recentPath, row.offsetTop]) : []);
  const focusIndex = oldRows.findIndex(row => row.contains(document.activeElement));
  const focusRemove = document.activeElement?.classList.contains('recent-remove');
  const fragment = document.createDocumentFragment();
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const slice = rec.slice(0, 24);
  const itemMap = new Map();
  slice.forEach(p => {
    const li = document.createElement('li');
    li.className = 'recent-item';
    li.dataset.recentPath = p;

    const card = document.createElement('div');
    card.className = 'recent-card';

    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'recent-card-btn';

    const name = String(p).split(/[\\/]/).pop() || p;
    const dir = String(p).slice(0, String(p).length - name.length).replace(/[\\/]+$/, '') || '';

    const nm = document.createElement('span');
    nm.className = 'recent-name';
    nm.textContent = name;
    nm.title = p;

    const dp = document.createElement('span');
    dp.className = 'recent-dir';
    dp.textContent = dir;
    dp.title = p;

    btn.appendChild(nm);
    btn.appendChild(dp);

    btn.addEventListener('click', e => {
      e.preventDefault();
      if (card.classList.contains('is-deleted')) {
        showToast(_t('toast.fileNotFound'));
        return;
      }
      const targetPath = card.dataset.resolvedPath || p;
      onOpen(targetPath);
    });

    const removeBtn = document.createElement('button');
    removeBtn.type = 'button';
    removeBtn.className = 'recent-remove';
    removeBtn.setAttribute('aria-label', _t('ai.delete'));
    removeBtn.title = _t('ai.delete');
    removeBtn.innerHTML = '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="18" y1="6" x2="6" y2="18"></line><line x1="6" y1="6" x2="18" y2="18"></line></svg>';
    removeBtn.addEventListener('click', async (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (removeBtn.getAttribute('aria-busy') === 'true') return;
      removeBtn.setAttribute('aria-busy', 'true');
      try {
        if (!await removeRecent(p)) showToast(_t('error.internal_error'));
      } finally {
        removeBtn.removeAttribute('aria-busy');
      }
    });

    card.appendChild(btn);
    card.appendChild(removeBtn);
    li.appendChild(card);
    fragment.appendChild(li);

    itemMap.set(p, { li, card, btn, nm, dp });
  });

  list.replaceChildren(fragment);
  for (const { li } of itemMap.values()) {
    if (!first.has(li.dataset.recentPath)) continue;
    const dy = first.get(li.dataset.recentPath) - li.offsetTop;
    if (dy) li.animate([{ transform: 'translateY(' + dy + 'px)' }, { transform: 'none' }],
      { duration: 230, easing: 'cubic-bezier(.2,.72,.24,1)' });
  }
  if (slide && focusIndex >= 0 && slice.length) {
    list.children[Math.min(focusIndex, slice.length - 1)]
      ?.querySelector(focusRemove ? '.recent-remove' : '.recent-card-btn')?.focus({ preventScroll: true });
  }

  if (!slice.length) return;
  checkRecentStatus(slice).then(items => {
    (items || []).forEach(item => {
      const entry = itemMap.get(item.path);
      if (!entry) return;
      if (item.status === 'deleted') {
        entry.card.classList.add('is-deleted');
        entry.nm.classList.add('is-deleted');
        entry.btn.setAttribute('aria-disabled', 'true');
        entry.btn.title = _t('toast.fileNotFound');
      } else if (item.status === 'moved') {
        entry.card.classList.add('is-moved');
        entry.card.dataset.resolvedPath = item.resolved_path;
        entry.dp.textContent = item.dir;
        entry.dp.title = item.resolved_path;
        entry.nm.title = item.resolved_path;
      }
    });
  }).catch(() => {});
}

function renderSidebarRecent(rec, slide = false) {
  const list = $('side-recent-list');
  $('side-recent-clear').disabled = !rec.length;
  renderRecentList(list, rec, loadFile, slide);
  if (!rec.length) showEmptyRecent(list, 'side-empty');
}

function showEmptyRecent(list, className) {
  const row = document.createElement('li');
  row.className = className;
  row.textContent = window.i18n?.t('history.noRecentFiles') || '暂无记录';
  list.replaceChildren(row);
}

function renderHistoryRecent(rec, slide = false) {
  const modal = $('history-modal');
  const list = $('history-list');
  renderRecentList(list, rec, path => { modal.classList.add('hidden'); loadFile(path); }, slide);
  if (!rec.length) showEmptyRecent(list, 'empty');
}

let recentRequest = 0;
async function refreshRecent({ slide = false } = {}) {
  const request = ++recentRequest;
  const rec = await getRecentEntries();
  if (request !== recentRequest) return;
  renderSidebarRecent(rec, slide);
  const box = $('recent-box');
  if (box) {
    box.classList.toggle('hidden', !rec.length);
    renderRecentList($('recent-list'), rec, loadFile, slide);
  }
  if ($('history-modal')?.classList.contains('hidden') === false) renderHistoryRecent(rec, slide);
}

async function openHistoryModal() {
  const rec = await getRecentEntries();
  renderHistoryRecent(rec);
  $('history-modal').classList.remove('hidden');
}

async function clearRecent() {
  const cleared = await window.ReadMDTask.run('clear-recent', runClearRecent, {
    trigger: ['history-clear', 'recent-clear', 'side-recent-clear']
  });
  if (cleared) await refreshRecent({ slide: true });
  return cleared;
}

async function runClearRecent() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  try {
    if (window.READMD_ENGINE !== 'rust' && hasPy && py.clear_recent) {
      const result = await py.clear_recent();
      if (result === false || result?.ok === false) throw new Error(result?.error || _t('audit.invalidResponse'));
    } else {
      const response = await apiFetch('/api/recent/clear', { method: 'POST' });
      const result = await response.json();
      if (!response.ok || result?.ok !== true) throw new Error(result?.error || 'HTTP ' + response.status);
    }
    await animateRecentExit(() => true);
    return true;
  } catch (error) {
    showToast(_t('audit.clearFailed', { error: error.message }));
    return false;
  }
}

async function addRecent(path) {
  if (!path) return;
  if (hasPy && py.add_recent) {
    try { await py.add_recent(path); } catch (e) { /* ignore */ }
  } else {
    try {
      await apiFetch('/api/recent/add', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ path })
      });
    } catch (e) { /* ignore */ }
  }
}

/* ---------------- 历史 / 状态 ---------------- */

function normalizePath(p) {
  return String(p || '').replace(/\\/g, '/').toLowerCase();
}

function pushHistory(path) {
  const n = normalizePath(path);
  state.history = state.history.slice(0, state.histIdx + 1);
  if (state.history[state.histIdx] !== n) {
    state.history.push(n);
    state.histIdx = state.history.length - 1;
  }
}

function historyBack() {
  if (state.histIdx > 0) {
    state.histIdx--;
    loadFile(state.history[state.histIdx]);
  }
}

function historyForward() {
  if (state.histIdx < state.history.length - 1) {
    state.histIdx++;
    loadFile(state.history[state.histIdx]);
  }
}

function setUnavailableReason(element, reason) {
  if (!element) return;
  if (element.disabled) {
    if (!element.dataset.actionTitle) element.dataset.actionTitle = element.title || '';
    if (reason) {
      element.title = reason;
      element.setAttribute('aria-description', reason);
    }
    return;
  }
  element.removeAttribute('aria-description');
  if (element.dataset.actionTitle) {
    element.title = element.dataset.actionTitle;
    delete element.dataset.actionTitle;
  }
}

function updateSidebarSummaryTitle(summary) {
  summary.title = Array.from(summary.children, item => item.textContent).filter(Boolean).join(' · ');
}

function updateSidebarStatistics(stats) {
  const summary = $('status-summary');
  if (!summary) return;
  summary.dataset.tab = state.activeTabId || '';
  const locale = window.i18n?.currentLang;
  const count = value => Number(value).toLocaleString(locale || undefined);
  $('status-words').textContent = stats ? window.i18n.t('reader.wordCount', { count: count(stats.words) }) : '';
  $('status-reading-time').textContent = stats ? window.i18n.t('reader.readingTime', { minutes: count(stats.minutes) }) : '';
  updateSidebarSummaryTitle(summary);
}

function updateStatus() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const isOfficePreview = state.mode === 'office-preview';
  const srcLabels = {
    convert: _t('menu.convert'),
    ocr: _t('menu.ocr'),
    url: _t('menu.web'),
    clipboard: _t('menu.clipboard')
  };
  $('status-left').textContent = (state.mode === 'virtual' ? '[' + (srcLabels[state.source] || state.source) + '] ' : '') + (state.sourceName || state.file || '');
  const parts = [];
  if (state.stats && !isOfficePreview) {
    const s = state.stats;
    const p2 = [];
    if (s.table) p2.push(_t('editor.table') + ' ' + s.table);
    if (s.bold) p2.push(_t('editor.bold') + ' ' + s.bold);
    if (s.math) p2.push(_t('editor.formula') + ' ' + s.math);
    if (s.heading) p2.push(_t('editor.h2') + ' ' + s.heading);
    if (s.misc) p2.push(_t('status.fixes') + ' ' + s.misc);
    parts.push(p2.length ? _t('status.fixes') + ' ' + p2.join('、') : _t('status.noFixNeeded'));
  }
  if (state.size) parts.push((state.size / 1024).toFixed(1) + ' KB');
  if (state.encoding) parts.push(state.encoding);
  $('status-right').textContent = state.mode === 'unavailable' ? _t('toast.openFailed') : parts.join(' · ');
  const isWelcome = state.mode === 'welcome';
  const hasDoc = (state.mode === 'file' || state.mode === 'virtual') && state.original != null;
  const summary = $('status-summary');
  if (summary) {
    if (summary.dataset.tab !== (state.activeTabId || '') || !hasDoc) updateSidebarStatistics(null);
    const ext = String(state.ext || state.sourceName?.match(/\.([a-z\d]{1,8})$/i)?.[1] || 'md').replace(/^\./, '').toUpperCase();
    $('status-format').textContent = /^(?:MARKDOWN|MDOWN|MKD|MKDN)$/.test(ext) ? 'MD' : ext;
    $('status-encoding').textContent = (state.encoding || '').toUpperCase();
    updateSidebarSummaryTitle(summary);
    $('statusbar').classList.toggle('hidden', !hasDoc && !isOfficePreview);
  }
  const canEdit = hasDoc && !state.editing;
  const canReload = state.mode === 'file' || isOfficePreview;
  const canSaveas = hasDoc;
  // 没有打开文档时禁用编辑；新建文档走 newDocument()。
  $('btn-edit').disabled = !hasDoc && !state.editing;
  setUnavailableReason($('btn-edit'), _t(isOfficePreview ? 'toast.noEditableContent' : 'toast.openDocumentToUse'));
  $('btn-reload').disabled = !canReload;
  $('btn-saveas').disabled = !canSaveas;
  if ($('btn-document-copy')) $('btn-document-copy').disabled = !hasDoc;
  setUnavailableReason($('btn-saveas'), _t(isOfficePreview ? 'toast.noEditableContent' : 'toast.openDocumentToUse'));
  if ($('btn-print')) {
    const canExport = hasPy || window.READMD_ENGINE === 'rust';
    $('btn-print').disabled = isWelcome || state.mode === 'unavailable' || isOfficePreview || !canExport;
    $('btn-print').title = _t('toolbar.export');
    $('btn-print').setAttribute('aria-label', _t('toolbar.export'));
    if (!canExport) setUnavailableReason($('btn-print'), _t('toast.exportBrowserNotice'));
  }
  if ($('btn-search')) $('btn-search').disabled = isWelcome || state.mode === 'unavailable' || isOfficePreview;
  setUnavailableReason($('btn-search'), _t('toast.searchNeedsDocument'));
  if ($('btn-presentation-menu')) $('btn-presentation-menu').disabled = !hasDoc;
  if ($('btn-run-all-chunks')) {
    const chunkCards = document.querySelectorAll('.code-chunk-card');
    const hasChunks = hasDoc && chunkCards.length > 0;
    $('btn-run-all-chunks').disabled = !hasChunks;
    if (hasChunks) {
      $('btn-run-all-chunks').classList.remove('hidden');
    } else {
      $('btn-run-all-chunks').classList.add('hidden');
    }
  }
  if ($('btn-share')) $('btn-share').disabled = !hasDoc;
  if ($('btn-fix')) $('btn-fix').disabled = !hasDoc;
  setUnavailableReason($('btn-fix'), _t('toast.openDocumentToUse'));
  if ($('btn-graph-menu')) {
    $('btn-graph-menu').disabled = !hasDoc;
    setUnavailableReason($('btn-graph-menu'), _t('toast.openDocumentToUse'));
  }
  if ($('btn-backlinks-menu')) {
    $('btn-backlinks-menu').disabled = !hasDoc;
    setUnavailableReason($('btn-backlinks-menu'), _t('toast.openDocumentToUse'));
  }
  if ($('btn-graph')) {
    $('btn-graph').disabled = !hasDoc;
    setUnavailableReason($('btn-graph'), _t('toast.openDocumentToUse'));
  }

  const btnHome = $('btn-home');
  if (btnHome) btnHome.disabled = isWelcome;
}

let goingHome = false;
async function goHome(options = {}) {
  const lifecycleOwner = window.ReadMDLifecycle?.owner();
  if (goingHome) return false;
  goingHome = true;
  const tabId = state.activeTabId;
  try {
    if(window.ReadMDInlineMath&&!await ReadMDInlineMath.leave())return false;
    if (!options.discardConfirmed && state.editing && !await (lifecycleOwner ? window.ReadMDLifecycle.within(lifecycleOwner, () => confirmExitEdit()) : confirmExitEdit())) return false;
    if (state.activeTabId !== tabId) return false;
    return resetHome();
  } finally { goingHome = false; }
}

function resetHome() {
  void window.ReadMDOffice?.releaseView();
  window.invalidateDocumentLoads?.();
  state.mode = 'welcome';
  state.file = null;
  state.sourceName = '';
  state.original = '';
  state.fixed = '';
  state.stats = null;
  state.size = 0;
  state.encoding = '';
  state.editing = false;
  state.activeTabId = null;
  state.headings = [];
  Object.assign(state.pagination, {
    enabled: false,
    mode: 'paged',
    rawContent: null,
    searchText: null,
    pages: [],
    allHeadings: [],
    totalPages: 0,
    currentPage: 0,
  });
  document.title = 'ReadMD';
  setFileTitle('', false);

  if ($('toc-list')) $('toc-list').innerHTML = `<div class="side-empty">${(window.i18n ? window.i18n.t('sidebar.emptyToc') : '') || '（当前文档暂无标题大纲）'}</div>`;
  if (typeof tocCache !== 'undefined') tocCache = { source: null, pageCount: 0 };

  if (state.welcomeHtml) {
    $('content').innerHTML = state.welcomeHtml;
    refreshRecent();
    bindWelcomeEvents();
    if (window.i18n && typeof window.i18n.translateDOM === 'function') {
      window.i18n.translateDOM($('content'));
    }
  }
  const editBar = $('edit-bar'); if (editBar) editBar.classList.add('hidden');
  const editWrap = $('edit-wrap'); if (editWrap) editWrap.classList.add('hidden');
  const pvWrap = $('preview-wrap'); if (pvWrap) pvWrap.classList.add('hidden');
  const pvSplitter = $('pv-splitter'); if (pvSplitter) pvSplitter.classList.add('hidden');
  const content = $('content'); if (content) content.classList.remove('hidden');
  const side = $('side'); if (side) side.classList.add('hidden');
  document.querySelectorAll('#toolbar .tool-btn').forEach(b => b.classList.remove('active'));
  closeSearch();
  closeMdPopups();
  if (window.ReadMDGraph) {
    if (typeof window.ReadMDGraph.close === 'function') window.ReadMDGraph.close();
    const panel = document.getElementById('backlinks-panel');
    if (panel) panel.classList.add('hidden');
    if (typeof window.ReadMDGraph.updateVisibility === 'function') {
      window.ReadMDGraph.updateVisibility(false);
    }
  }
  showPaginationBar(false);
  updateStatus();
  renderTabsBar();
  return true;
}


function bindWelcomeEvents() {
  if ($('w-open')) $('w-open').onclick = () => { loadFileDialog(); };
  if ($('w-folder')) $('w-folder').onclick = openFolder;
  if ($('w-new')) $('w-new').onclick = () => { newDocument(); };
  if ($('w-ai')) $('w-ai').onclick = toggleAiPanel;
  if ($('w-convert')) $('w-convert').onclick = openConvertModal;
  if ($('w-web')) $('w-web').onclick = openWebDialog;
  if ($('w-ocr')) $('w-ocr').onclick = () => chooseFile('ocr');
  if ($('recent-clear')) $('recent-clear').onclick = clearRecent;
}



/* ---------------- 自动刷新 ---------------- */

let autoReloadTimer = null;
let autoReloadGeneration = 0;
let autoReloadAbort = null;
function startAutoReload() {
  stopAutoReload();
  const generation = autoReloadGeneration;
  const current = () => generation === autoReloadGeneration && state.autoReload;
  const poll = async () => {
    if (!current()) return;
    try {
      if (state.editing) return;
      for (const tab of [...state.tabs]) {
        if (!current() || state.editing) break;
        if (tab.mode !== 'file' || !tab.path || tab.isDirty || tab.externalChanged) continue;
        const path = tab.path, revision = tab.revision, mtime = tab.mtime;
        const controller = new AbortController();
        autoReloadAbort = controller;
        const deadline = setTimeout(() => controller.abort(), 15000);
        try {
          const r = await apiFetch('/api/file?p=' + encodeURIComponent(path) + '&meta=1', { signal: controller.signal });
          if (!r.ok) continue;
          const d = await r.json();
          if (!current() || state.editing || !state.tabs.includes(tab) || tab.path !== path || tab.isDirty || tab.revision !== revision || tab.mtime !== mtime) continue;
          // Content hashes catch fast edits, restored timestamps and sync tools
          // that preserve mtime. The kernel already returns this revision.
          const changed = d.revision && revision ? d.revision !== revision : d.mtime !== mtime;
          if (!changed) continue;
          if (tab.id === state.activeTabId) {
            await loadFile(path, { force: true, backgroundRefresh: current });
          } else {
            tab.externalChanged = true;
            renderTabsBar();
          }
        } catch (_) { /* A missing/offline file does not block later tabs. */ }
        finally {
          clearTimeout(deadline);
          if (autoReloadAbort === controller) autoReloadAbort = null;
        }
      }
    } finally {
      if (current()) autoReloadTimer = setTimeout(poll, 2500);
    }
  };
  autoReloadTimer = setTimeout(poll, 2500);
}
function stopAutoReload() {
  autoReloadGeneration++;
  if (autoReloadTimer) clearTimeout(autoReloadTimer);
  autoReloadTimer = null;
  autoReloadAbort?.abort();
  autoReloadAbort = null;
}

function syncBuildVersionLabels() {
  syncVersionLabels(document.documentElement.dataset.version);
}

function syncVersionLabels(version) {
  if (!version) return;
  const label = 'v' + version.replace(/^[vV]/, '');
  for (const id of ['status-version', 'menu-version-label']) if ($(id)) $(id).textContent = label;
}
