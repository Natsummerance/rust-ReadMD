'use strict';
/* ============================================================
   ReadMD Editor - Live Split Preview & Scroll Sync
   ============================================================ */

/* ---------------- 编辑实时预览（左/右/下/上 + 滚动同步） ---------------- */

let pvTimer = null;
let pvLast = '';
let pvEditorEl = null;
let pvRenderEpoch = 0;
let editorOpenEpoch = 0;

function hasUnsavedEditorChanges() {
  if (!state.editing) return false;
  return getEditContent() !== (state.original || '') || Boolean(getActiveTab()?.isVirtual && getActiveTab()?.unsavedCreation);
}

function syncSavedTab(path, content) {
  const tab = typeof findTabByPath === 'function' ? findTabByPath(path) : null;
  if (!tab) return;
  tab.content = content;
  tab.original = content;
  tab.fixed = content;
  tab.fixes = [];
  tab.isDirty = false;
  tab.externalChanged = false;
}

function applySavedMtime(result) {
  if (result && typeof result.mtime === 'number') {
    state.mtime = result.mtime;
    const tab = typeof getActiveTab === 'function' ? getActiveTab() : null;
    if (tab) tab.mtime = result.mtime;
  }
}

async function renderSavedDocument(content) {
  state.original = content;
  state.fixed = content;
  state.fixes = [];
  state.stats = {};
  if (typeof setFixes === 'function') setFixes([], {});
  if (typeof renderContent === 'function') {
    const contentEl = document.getElementById('content');
    const page = state.pagination?.enabled && state.pagination.mode === 'paged' ? state.pagination.currentPage : 0;
    const scroll = contentEl?.scrollTop || 0;
    await renderContent(content, state.sourceName || (state.file ? state.file.split(/[\\/]/).pop() : 'document'));
    if (page > 0) await renderPage(page, null, true);
    requestAnimationFrame(() => {
      if (contentEl) contentEl.scrollTop = scroll;
    });
  }
}

function getEditContent() {
  const text = cmView ? cmView.state.doc.toString() : ($('edit-area') && $('edit-area').value || '');
  const original = state.original ?? '';
  // Both editors normalize line endings; opening a file is not a change.
  if (text === original.replace(/\r\n?/g, '\n')) return original;
  if (original.includes('\r\n') && !/(^|[^\r])\n/.test(original)) return text.replace(/\r?\n/g, '\r\n');
  if (original.includes('\r') && !original.includes('\n')) return text.replace(/\r?\n/g, '\r');
  return text;
}

function setPvLayout(layout) {
  if (['none', 'left', 'right', 'bottom', 'top'].indexOf(layout) < 0) layout = 'none';
  if (layout === 'none' && typeof switchEditAiToChatPanel === 'function') {
    switchEditAiToChatPanel();
  }
  state.pvLayout = layout;
  applyPvLayout();
}

function updatePvLabel(layout = state.pvLayout || 'none') {
  for (const button of document.querySelectorAll('.pv-btn')) {
    const active = button.dataset.pv === layout;
    button.classList.toggle('active', active);
    button.setAttribute('aria-pressed', String(active));
  }
  $('edit-view-trigger')?.classList.toggle('is-on', layout !== 'none');
}

function applyPvLayout({ persist = true, updatePanels = true } = {}) {
  const layout = state.pvLayout || 'none';
  updatePvLabel(layout);
  const mc = $('main-col');

  const pw = $('preview-wrap');
  if (!mc || !pw) return;
  mc.classList.remove('pv-left', 'pv-right', 'pv-bottom', 'pv-top');
  mc.classList.remove('pv-auto-hidden');
  if (state.editing && layout !== 'none') {
    // 预览界面和AI对话界面不能同时出现：若开启预览，自动收起 AI 对话面板
    const aiPanel = $('ai-panel');
    if (updatePanels && aiPanel && !aiPanel.classList.contains('hidden')) {
      aiPanel.classList.add('hidden');
    }
    mc.classList.add('pv-' + layout);
    const bounds = mc.getBoundingClientRect();
    const horizontal = layout === 'left' || layout === 'right';
    // A sidebar can leave too little room even on a wide window. Keep both
    // source and preview usable, retaining the user's split for a wider host.
    const constrained = horizontal ? window.innerWidth < 740 || bounds.width < 680 : bounds.height < 520;
    mc.classList.toggle('pv-auto-hidden', constrained);
    pw.classList.toggle('hidden', constrained);
    $('pv-splitter').classList.toggle('hidden', constrained);
    if (!constrained) {
      applyPvSplit();
      schedulePreview();
    }
  } else {
    if(window.ReadMDPublication)ReadMDPublication.stopPaged();
    pw.classList.add('hidden');
    $('pv-splitter').classList.add('hidden');
  }
  // AI 写入时临时收起预览（_pvLayoutBeforeAi），不能覆盖用户记住的布局。
  if (persist && !state._pvLayoutBeforeAi) saveSettings();
  measureEditorLayout();
}

/* 每个文档记住上次的光标与滚动位置，再次进入编辑时恢复。 */
function editMemoryKey() {
  const id = state.file || state.sourceName || '';
  return id ? 'readmd_edit_pos:' + id : '';
}

function rememberEditPosition() {
  const key = editMemoryKey();
  if (!cmView) return;
  // Public geometry reads flush a pending resize. Capture all position data
  // after that flush, rather than mixing an old snapshot with a new height map.
  // A caller inside a CodeMirror update cannot read layout; retain its prior
  // position instead of caching inconsistent geometry in that exceptional case.
  try { cmView.lineBlockAtHeight(0); } catch (_) { return; }
  // CodeMirror's snapshot restores a document anchor after its new viewport
  // has been measured, including wrapped lines and resized split panes.
  const tab = getActiveTab();
  if (tab && typeof cmView.scrollSnapshot === 'function') tab.editorScrollSnapshot = cmView.scrollSnapshot();
  if (!key) return;
  try {
    const top = cmView.scrollDOM.scrollTop;
    let block = cmView.lineBlockAtHeight(top + 8);
    const first = cmView.viewportLineBlocks[0];
    if (first && block.from < cmView.viewport.from && first.top - top <= 200) block = first;
    localStorage.setItem(key, JSON.stringify({ a: cmView.state.selection.main.head,
      selection: cmView.state.selection.toJSON(), t: top, l: cmView.scrollDOM.scrollLeft,
      anchor: { from: block.from, offset: block.top - top } }));
  } catch (e) { /* storage full or disabled */ }
}

/* 新建空白文档并直接进入编辑（欢迎页按钮、Ctrl+N、命令面板共用）。 */
async function newDocument() {
  if (state.editing && !await confirmExitEdit()) return;
  await renderVirtual('', '', '', '', []);
  await toggleEdit();
}

function restoreEditPosition() {
  // A reused EditorState already contains every oriented selection and its
  // native scroll snapshot. The persistent caret fallback must not collapse it.
  if (cmReusedState) { measureEditorLayout(); return; }
  const key = editMemoryKey();
  if (!key || !cmView) return;
  const view = cmView, tabId = state.activeTabId;
  try {
    const m = JSON.parse(localStorage.getItem(key) || 'null');
    if (!m) return;
    const anchor = Math.max(0, Math.min(Number(m.a) || 0, view.state.doc.length));
    const sourceAnchor = Number.isInteger(m.anchor?.from) && m.anchor.from >= 0 && m.anchor.from <= view.state.doc.length && Number.isFinite(m.anchor.offset)
      ? m.anchor : null;
    let selection = { anchor };
    try {
      const saved = window.ReadMDCodeMirror.EditorSelection.fromJSON(m.selection);
      if (saved.ranges.every(range => range.from >= 0 && range.to <= view.state.doc.length)) selection = saved;
    } catch (_) { /* Older profiles stored only a caret. */ }
    view.dispatch({ selection, effects: sourceAnchor
      ? window.ReadMDCodeMirror.EditorView.scrollIntoView(sourceAnchor.from, { y: 'start', yMargin: 0 }) : [] });
    // This is a saved-position restore, scheduled on CodeMirror's measured
    // viewport. Capture the view/tab so rapid document switches cannot apply
    // an old callback to a newly mounted editor.
    const current = () => view === cmView && state.activeTabId === tabId && state.editing;
    view.requestMeasure({ key: restoreEditPosition, read: () => {
      if (!current()) return null;
      // The source anchor is stable when a newly created view refines its
      // wrapped-line height estimates. Older profiles retain the pixel fallback.
      return Math.max(0, sourceAnchor ? view.lineBlockAt(sourceAnchor.from).top - sourceAnchor.offset : Number(m.t) || 0);
    }, write: top => {
      if (!current() || top === null) return;
      view.scrollDOM.scrollTop = top;
      view.scrollDOM.scrollLeft = Math.max(0, Number(m.l) || 0);
      view.requestMeasure();
    } });
  } catch (e) { /* ignore corrupt entry */ }
}

function applyPvSplit() {
  const pw = $('preview-wrap'); if (!pw) return;
  const horizontal = state.pvLayout === 'left' || state.pvLayout === 'right';
  const key = horizontal ? 'pvSplitX' : 'pvSplitY';
  const raw = Number(state[key]);
  const pct = Math.max(25, Math.min(70, Number.isFinite(raw) ? raw : (horizontal ? 50 : 46)));
  state[key] = pct;
  const splitter = $('pv-splitter');
  let effective = pct;
  if (horizontal) {
    const available = Math.max(0, $('main-col').clientWidth - (splitter?.getBoundingClientRect().width || 0));
    const minimum = Math.min(320, available / 2);
    const width = Math.max(minimum, Math.min(available - minimum, available * pct / 100));
    pw.style.flexBasis = width + 'px';
    if (available) effective = width / available * 100;
  } else pw.style.flexBasis = pct + '%';
  if (splitter) {
    splitter.setAttribute('aria-valuemin', '25');
    splitter.setAttribute('aria-valuemax', '70');
    splitter.setAttribute('aria-valuenow', String(Math.round(effective)));
    splitter.setAttribute('aria-valuetext', `${Math.round(effective)}%`);
    splitter.setAttribute('aria-orientation', horizontal ? 'vertical' : 'horizontal');
  }
  measureEditorLayout();
}

function bindPvSplitter() {
  const bar = $('pv-splitter'); const mc = $('main-col'); if (!bar || !mc) return;
  const update = e => {
    const r = mc.getBoundingClientRect(); let pct;
    if (state.pvLayout === 'left') pct = (e.clientX - r.left) / r.width * 100;
    else if (state.pvLayout === 'right') pct = (r.right - e.clientX) / r.width * 100;
    else if (state.pvLayout === 'top') pct = (e.clientY - r.top) / r.height * 100;
    else pct = (r.bottom - e.clientY) / r.height * 100;
    pct = Math.max(25, Math.min(70, pct));
    if (state.pvLayout === 'left' || state.pvLayout === 'right') state.pvSplitX = pct; else state.pvSplitY = pct;
    applyPvSplit();
  };
  bar.addEventListener('pointerdown', e => { bar.setPointerCapture(e.pointerId); update(e); });
  bar.addEventListener('pointermove', e => { if (bar.hasPointerCapture(e.pointerId)) update(e); });
  bar.addEventListener('pointerup', e => { if (bar.hasPointerCapture(e.pointerId)) bar.releasePointerCapture(e.pointerId); saveSettings(); });
  bar.addEventListener('keydown', e => { if (!['ArrowLeft','ArrowRight','ArrowUp','ArrowDown'].includes(e.key)) return; e.preventDefault(); const delta = (e.key === 'ArrowRight' || e.key === 'ArrowDown') ? 2 : -2; if (state.pvLayout === 'left' || state.pvLayout === 'right') state.pvSplitX = Math.max(25, Math.min(70, state.pvSplitX + delta)); else state.pvSplitY = Math.max(25, Math.min(70, state.pvSplitY + delta)); applyPvSplit(); saveSettings(); });
  window.addEventListener('resize', () => requestAnimationFrame(() => {
    updatePvLabel();
    applyPvLayout({ persist: false, updatePanels: false });
  }));
  if (typeof ResizeObserver === 'function') {
    let width = -1, height = -1;
    new ResizeObserver(entries => {
      const bounds = entries[0].contentRect;
      if (bounds.width === width && bounds.height === height) return;
      width = bounds.width; height = bounds.height;
      if (state.editing) applyPvLayout({ persist: false, updatePanels: false });
    }).observe(mc);
  }
}

/* Which pane the user is driving: scroll events from the other pane are
   echoes of our own programmatic scrolling and must not bounce back. */
let pvScrollDriver = null;
let pvScrollDriverTimer = null;
let pvSyncFrame = 0;
function cancelPvScrollSync() {
  if (pvSyncFrame) cancelAnimationFrame(pvSyncFrame);
  pvSyncFrame = 0;
  if (pvScrollDriverTimer) clearTimeout(pvScrollDriverTimer);
  pvScrollDriverTimer = null;
  pvScrollDriver = null;
  isSyncingFromEditor = isSyncingFromPreview = false;
}
function pvClaimScroll(who) {
  pvScrollDriver = who;
  if (pvScrollDriverTimer) clearTimeout(pvScrollDriverTimer);
  pvScrollDriverTimer = setTimeout(() => { pvScrollDriver = null; }, 160);
}
// Kept for callers that read these flags.
let isSyncingFromEditor = false;
let isSyncingFromPreview = false;

/* Preview refresh: the first keystroke after a pause renders on the next
   frame (instant feel), a burst of typing is coalesced, and the delay grows
   with document size so huge files stay responsive. */
let pvLastRenderAt = 0;
function schedulePreview() {
  if (pvTimer) clearTimeout(pvTimer);
  if (state.liveUpdate === false) return; // Save-only mode
  if (state.pvLayout === 'none' || !state.editing) return;
  const size = getEditContent().length;
  const settle = size >= 100000 ? 600 : size >= 30000 ? 320 : 140;
  const idle = Date.now() - pvLastRenderAt > settle * 2;
  pvTimer = setTimeout(renderPreview, idle ? 16 : settle);
}

/* Replace only the top-level blocks whose HTML changed, so MathJax output,
   diagrams and images elsewhere in the pane are not re-rendered. */
function pvPatchPane(pane, html) {
  const tpl = document.createElement('template');
  tpl.innerHTML = html;
  const next = Array.from(tpl.content.childNodes).filter(n => n.nodeType === 1 || (n.nodeType === 3 && n.textContent.trim()));
  const prev = Array.from(pane.childNodes);
  if (!prev.length || !pane.__pvSource || Math.abs(prev.length - next.length) > 400) {
    pane.innerHTML = '';
    next.forEach((n, i) => { if (n.nodeType === 1) n.__pvSource = n.outerHTML; pane.appendChild(n); });
    pane.__pvSource = true;
    return next.filter(n => n.nodeType === 1);
  }
  const key = n => n.nodeType === 1 ? (n.__pvSource || n.outerHTML).replace(/\sdata-source-line="\d+"/, '') : n.textContent;
  const prevKeys = prev.map(key);
  const nextKeys = next.map(n => n.nodeType === 1 ? n.outerHTML.replace(/\sdata-source-line="\d+"/, '') : n.textContent);
  let head = 0;
  while (head < prev.length && head < next.length && prevKeys[head] === nextKeys[head]) head++;
  let tail = 0;
  while (tail < prev.length - head && tail < next.length - head && prevKeys[prev.length - 1 - tail] === nextKeys[next.length - 1 - tail]) tail++;
  // Unchanged blocks keep their node, only their source line is refreshed.
  const syncLine = (oldNode, newNode) => {
    if (oldNode.nodeType !== 1) return;
    const l = newNode.getAttribute('data-source-line');
    if (l) oldNode.setAttribute('data-source-line', l);
  };
  for (let i = 0; i < head; i++) syncLine(prev[i], next[i]);
  for (let i = 0; i < tail; i++) syncLine(prev[prev.length - 1 - i], next[next.length - 1 - i]);
  const anchor = tail ? prev[prev.length - tail] : null;
  for (let i = head; i < prev.length - tail; i++) prev[i].remove();
  const fresh = [];
  for (let i = head; i < next.length - tail; i++) {
    const n = next[i];
    if (n.nodeType === 1) { n.__pvSource = n.outerHTML; fresh.push(n); }
    pane.insertBefore(n, anchor);
  }
  return fresh;
}

async function renderPreview() {
  pvTimer = null;
  const renderEpoch = ++pvRenderEpoch;
  const pane = $('preview-pane');
  if (!pane || state.pvLayout === 'none' || !state.editing) return;
  const source = getEditContent(),view=cmView,tab=state.activeTabId;
  let src = source;
  const current=()=>renderEpoch===pvRenderEpoch&&state.editing&&state.pvLayout!=='none'&&cmView===view&&state.activeTabId===tab&&getEditContent()===source;
  if(state.pvPublication&&view){await ReadMDPublication.renderPaged(pane,{view,tab,current});return;}
  ReadMDPublication.stopPaged();pane.classList.remove('publication-paged');
  if (source === pvLast) return;

  if(source.includes('[^')&&!window.ReadMDReader){await loadReaderAssets();if(!current())return;}

  if(window.ReadMDPublication){src=await ReadMDPublication.prepare(src,state.file||'');if(!current())return;}

  // 预处理 @import
  if (window.processDocImports) {
    src = await window.processDocImports(src, state.file || '');
    if (!current()) return;
  }

  let html;
  try {
  // READMD_MATH_CONTEXT_BEGIN
    if(window.ReadMDMathContext){
      const mathDoc=view?.state.doc;
      const mathCurrent=()=>renderEpoch===pvRenderEpoch&&state.editing&&state.pvLayout!=='none'&&cmView===view&&state.activeTabId===tab&&view?.state.doc===mathDoc;
      try{src=await ReadMDMathContext.prepareSource(source,src,{scope:pane,current:mathCurrent});}
      catch(error){if(!mathCurrent()||error.name==='AbortError')return;src=ReadMDMathContext.errorMarkup(source,error);}
      if(!current())return;
    }
  // READMD_MATH_CONTEXT_END
    let transformed = window.readerPrepare ? readerPrepare(src) : src;
    if (window.transformWikilinks) transformed = transformWikilinks(transformed);
    if (window.transformAcademicCallouts) transformed = transformAcademicCallouts(transformed);
    const prot = protectMath(transformed);
    if (window.parseMarkdownWithSourceMap) {
      html = restoreMath(parseMarkdownWithSourceMap(prot.src), prot.saved);
    } else {
      html = restoreMath(marked.parse(prot.src, { gfm: true, breaks: !!(state && state.breakOnSingleNewline) }), prot.saved);
    }
  } catch (e) {
    const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
    html = '<p class="ai-err">' + (_t('editor.previewRenderFail') || '预览渲染失败') + '</p>';
  }
  if (!current()) return;
  pvLastRenderAt = Date.now();
  const safe = window.sanitizeRenderedHtml ? window.sanitizeRenderedHtml(html) : html;
  const fresh = pvPatchPane(pane, safe);
  // :only-child ignores surrounding text nodes. Mark true standalone image
  // paragraphs explicitly so an inline symbol cannot widen ordinary prose.
  for (const block of fresh) {
    if (block.tagName !== 'P') continue;
    const children = [...block.childNodes].filter(node => node.nodeType !== 3 || node.textContent.trim());
    const media = children.length === 1 ? children[0] : null;
    const image = media?.nodeName === 'IMG' || media?.nodeName === 'A' && media.children.length === 1 && media.firstElementChild.nodeName === 'IMG' && !media.textContent.trim();
    block.classList.toggle('pv-figure', Boolean(image));
  }
  if(window.ReadMDReader)ReadMDReader.enhanceFootnotes(pane);
  if(window.ReadMDPublication)ReadMDPublication.applyLayout(pane);
  window.ReadMDTableView?.observe(pane);
  // Cache only a committed render. A second request for the same source must
  // not invalidate an in-flight render and then skip it as already displayed.
  pvLast = source;
  ensureHeadingIds(pane);
  if (!fresh.length) return;
  // Post-process only the blocks that changed: fixLinks binds click handlers,
  // so it sees just the fresh links while heading lookup spans the whole pane.
  const freshLinks = fresh.flatMap(n => (n.tagName === 'A' ? [n] : Array.from(n.querySelectorAll('a'))));
  freshLinks.push(...pane.querySelectorAll('.rd-footnotes a'));
  fixLinks({ querySelectorAll: sel => (sel === 'a' ? freshLinks : pane.querySelectorAll(sel)) });
  fixImages(pane);
  // Schedule the pane as a batch so large math documents can defer offscreen
  // formulas. Already rendered MathJax containers are excluded by its adapter.
  renderMath(pane);
  if (window.renderAllCodeChunks) renderAllCodeChunks(pane);
  if (window.renderAllDiagrams) renderAllDiagrams(pane);
  if (state.pvSync) pvSyncFromEditor();
}

function getEditorVisibleLine() {
  const pos = pvEditorTopPosition();
  return pos ? Math.max(1, Math.floor(pos.line)) : 1;
}

/* Fractional source line at the top edge of the editor viewport. */
function pvEditorTopPosition() {
  if (cmView && cmView.lineBlockAtHeight) {
    try {
      const top = cmView.scrollDOM.scrollTop;
      // Heights inside lineBlockAtHeight are relative to the document top.
      const docTop = cmView.documentTop - cmView.scrollDOM.getBoundingClientRect().top + top;
      const y = Math.max(0, top - docTop);
      const block = cmView.lineBlockAtHeight(y);
      const line = cmView.state.doc.lineAt(block.from).number;
      const frac = block.height > 0 ? Math.min(1, Math.max(0, (y - block.top) / block.height)) : 0;
      return { line: line + frac, max: cmView.scrollDOM.scrollHeight - cmView.scrollDOM.clientHeight, top };
    } catch (e) {
      return null;
    }
  }
  const ta = $('edit-area');
  if (ta) {
    const totalLines = ta.value.split('\n').length;
    const pct = ta.scrollTop / Math.max(1, ta.scrollHeight - ta.clientHeight);
    return { line: 1 + pct * (totalLines - 1), max: ta.scrollHeight - ta.clientHeight, top: ta.scrollTop };
  }
  return null;
}

/* [{line, top}] for every preview element carrying a source line, sorted. */
function pvAnchors(wrap, pane) {
  const base = wrap.getBoundingClientRect().top - wrap.scrollTop;
  const out = [];
  pane.querySelectorAll('[data-source-line]').forEach(el => {
    const line = parseInt(el.dataset.sourceLine, 10);
    if (!line || !el.getClientRects().length) return;
    const top = el.getBoundingClientRect().top - base;
    if (out.length && (line <= out[out.length - 1].line || top < out[out.length - 1].top)) return;
    out.push({ line, top });
  });
  return out;
}

function pvSyncFromEditor() {
  if(state.pvPublication)return;
  if (!state.editing || !state.pvSync || state.pvLayout === 'none' || pvScrollDriver === 'preview') return;
  if (pvSyncFrame) return;
  const view = cmView, tabId = state.activeTabId, layout = state.pvLayout;
  const frame = requestAnimationFrame(() => {
    if (pvSyncFrame !== frame) return;
    pvSyncFrame = 0;
    if (!state.editing || cmView !== view || state.activeTabId !== tabId || state.pvLayout !== layout || !state.pvSync || state.pvPublication) return;
    pvClaimScroll('editor');
    const dst = $('preview-wrap');
    const pane = $('preview-pane');
    const pos = pvEditorTopPosition();
    if (!dst || !pane || !pos) return;
    const maxDst = dst.scrollHeight - dst.clientHeight;
    if (maxDst <= 0) return;
    if (pos.top <= 1) { dst.scrollTop = 0; return; }
    if (pos.max > 0 && pos.top >= pos.max - 1) { dst.scrollTop = maxDst; return; }
    const anchors = pvAnchors(dst, pane);
    if (!anchors.length) {
      if (pos.max > 0) dst.scrollTop = (pos.top / pos.max) * maxDst;
      return;
    }
    let i = 0;
    while (i + 1 < anchors.length && anchors[i + 1].line <= pos.line) i++;
    const a = anchors[i];
    const b = anchors[i + 1];
    let y;
    if (pos.line < a.line) y = a.top * (pos.line - 1) / Math.max(1, a.line - 1);
    else if (b) y = a.top + (b.top - a.top) * (pos.line - a.line) / Math.max(1e-6, b.line - a.line);
    else {
      const lines = cmView ? cmView.state.doc.lines : a.line + 1;
      y = a.top + (dst.scrollHeight - a.top) * (pos.line - a.line) / Math.max(1, lines + 1 - a.line);
    }
    dst.scrollTop = Math.max(0, Math.min(maxDst, y - 12));
  });
  pvSyncFrame = frame;
}

function pvSyncFromPreview() {
  if(state.pvPublication)return;
  if (!state.editing || !state.pvSync || state.pvLayout === 'none' || pvScrollDriver === 'editor') return;
  if (pvSyncFrame) return;
  const view = cmView, tabId = state.activeTabId, layout = state.pvLayout;
  const frame = requestAnimationFrame(() => {
    if (pvSyncFrame !== frame) return;
    pvSyncFrame = 0;
    if (!state.editing || cmView !== view || state.activeTabId !== tabId || state.pvLayout !== layout || !state.pvSync || state.pvPublication) return;
    pvClaimScroll('preview');
    const src = $('preview-wrap');
    const pane = $('preview-pane');
    if (!src || !pane) return;
    const maxSrc = src.scrollHeight - src.clientHeight;
    const y = src.scrollTop + 12;
    const scroller = cmView ? cmView.scrollDOM : $('edit-area');
    if (!scroller) return;
    const maxDst = scroller.scrollHeight - scroller.clientHeight;
    if (src.scrollTop <= 1) { scroller.scrollTop = 0; return; }
    if (maxSrc > 0 && src.scrollTop >= maxSrc - 1) { scroller.scrollTop = maxDst; return; }
    const anchors = pvAnchors(src, pane);
    if (!anchors.length || !cmView) {
      if (maxSrc > 0) scroller.scrollTop = (src.scrollTop / maxSrc) * maxDst;
      return;
    }
    let i = 0;
    while (i + 1 < anchors.length && anchors[i + 1].top <= y) i++;
    const a = anchors[i], b = anchors[i + 1];
    let line;
    if (y < a.top) line = 1 + (a.line - 1) * (y / Math.max(1, a.top));
    else if (b) line = a.line + (b.line - a.line) * (y - a.top) / Math.max(1, b.top - a.top);
    else line = a.line + (y - a.top) / Math.max(1, src.scrollHeight - a.top) * (cmView.state.doc.lines + 1 - a.line);
    const doc = cmView.state.doc;
    const n = Math.min(doc.lines, Math.max(1, Math.floor(line)));
    try {
      const block = cmView.lineBlockAt(doc.line(n).from);
      const docTop = cmView.documentTop - scroller.getBoundingClientRect().top + scroller.scrollTop;
      const target = docTop + block.top + block.height * Math.min(1, line - n);
      scroller.scrollTop = Math.max(0, Math.min(maxDst, target));
    } catch (e) { /* ignore */ }
  });
  pvSyncFrame = frame;
}

function alignEditorAndPreview() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  pvSyncFromEditor();
  showToast(_t('editor.previewAligned'), 1200);
}
window.alignEditorAndPreview = alignEditorAndPreview;

function updatePreviewOptions() {
  const sync = $('pv-sync');
  const publication = $('pv-publication');
  if (sync) {
    sync.checked = !!state.pvSync;
    sync.disabled = !!state.pvPublication;
  }
  if (publication) publication.checked = !!state.pvPublication;
}

function bindPreviewControls() {
  document.querySelectorAll('.pv-btn').forEach(button => {
    button.addEventListener('click', event => {
      setPvLayout(button.dataset.pv);
      closeMdPopups({ restoreFocus: event.detail === 0 });
    });
  });
  const sync = $('pv-sync');
  sync.addEventListener('change', () => {
    state.pvSync = sync.checked;
    saveSettings();
  });
  const publication = $('pv-publication');
  publication.addEventListener('change', async () => {
    const wanted = publication.checked;
    const tab = state.activeTabId;
    const view = cmView;
    publication.disabled = true;
    try {
      const ready = !wanted || (view && await ReadMDCapabilities.ensure('typst') &&
        await ReadMDCapabilities.ensurePublication(view.state.doc.toString(), {
          ...state.export?.options, pdf: { engine: 'typst' }
        }));
      if (state.activeTabId !== tab || cmView !== view || !state.editing) return;
      state.pvPublication = !!(wanted && ready);
      pvLast = '';
      schedulePreview();
    } catch {
      if (state.activeTabId === tab && cmView === view && state.editing) {
        showToast(i18n.t('editor.previewRenderFail'));
      }
    } finally {
      publication.disabled = false;
      updatePreviewOptions();
    }
  });
  $('preview-wrap').addEventListener('scroll', pvSyncFromPreview);
  bindPvSplitter();
}

function applyPvUi() {
  updatePreviewOptions();
  setPvLayout(state.pvLayout);
}

async function toggleEdit() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  if (typeof getActiveTab === 'function' && (getActiveTab()?._renamePending || getActiveTab()?._renameInFlight)) {
    showToast(_t('review.busy'));
    return;
  }
  if (state.editing) {
    if (!await confirmExitEdit()) return;
    applyPvUi();
    return;
  }
  // 没有打开文档时不能编辑（新建文档请用 Ctrl+N / 欢迎页“新建”）；空文件可以编辑。
  if (state.original == null || (state.mode === 'welcome' && !state.file)) { showToast(_t('toast.noEditableContent') || '没有可编辑的内容'); return; }
  const epoch = ++editorOpenEpoch;
  const tabId = state.activeTabId;
  const activeTab = typeof getActiveTab === 'function' ? getActiveTab() : null;
  const editorContent = activeTab?.isDirty ? (activeTab.content ?? state.original ?? '') : (state.original ?? '');
  // The fallback is also the draft snapshot while CodeMirror is loading.
  $('edit-area').value = editorContent;
  $('edit-bar').classList.remove('hidden');
  $('content').classList.add('hidden');
  state.editing = true;
  $('main-col')?.classList.add('is-editing');
  setEditBtn(_t('editor.editing') || '编辑中');
  pvLast = '';
  try {
    await loadCodeMirror();
  } catch (e) { /* 退回 textarea */ }
  if (epoch !== editorOpenEpoch || !state.editing || state.activeTabId !== tabId) return;
  let cmMounted = false;
  if (window.ReadMDCodeMirror) {
    $('edit-area').classList.add('hidden');
    $('edit-wrap').classList.remove('hidden');
    // Establish the final split geometry before constructing CodeMirror's
    // virtual viewport. It must not first measure the reader's full width.
    applyPvUi();
    // 旧版或损坏的 CodeMirror 包会让 createEditor 抛错：退回 textarea，避免卡在空白编辑页。
    try { createEditor(editorContent); cmMounted = !!cmView; } catch (e) {
      console.error(e);
      try { destroyEditor(); } catch (_) { /* ignore */ }
    }
  }
  if (cmMounted) {
    pvEditorEl = cmView.scrollDOM;
    pvEditorEl.addEventListener('scroll', pvSyncFromEditor);
    restoreEditPosition();
    cmView.focus();
  } else {
    $('edit-wrap').classList.add('hidden');
    $('edit-area').classList.remove('hidden');
    $('edit-area').value = editorContent;
    pvEditorEl = $('edit-area');
    pvEditorEl.addEventListener('scroll', pvSyncFromEditor);
    $('edit-area').focus();
  }
  applyPvUi();
  syncSearchMode();
  if (window.ReadMDReview) {
    if (!cmMounted) ReadMDReview.mount(null, activeTab, editorContent);
    await ReadMDReview.ensure(activeTab, editorContent);
    if (epoch !== editorOpenEpoch || !state.editing || state.activeTabId !== tabId) return;
  }
  if(window.ReadMDInlineMath)await ReadMDInlineMath.restore();
  if (epoch === editorOpenEpoch && state.activeTabId === tabId) measureEditorLayout();
}

async function confirmExitEdit() {
  if(window.ReadMDInlineMath&&!await ReadMDInlineMath.leave())return false;
  if(window.ReadMDReview&&!await ReadMDReview.flush())return false;
  if (!hasUnsavedEditorChanges()) {
    exitEdit();
    return true;
  }
  const action = await promptDirtyClose(state.sourceName || state.file || 'document');
  if (action === 'cancel') return false;
  if (action === 'save') {
    await saveEdit({ exitAfterSave: true });
    return !state.editing;
  }
  const activeTab = typeof getActiveTab === 'function' ? getActiveTab() : null;
  if (window.ReadMDRecovery && !await window.ReadMDRecovery.discard(activeTab)) return false;
  await window.ReadMDCollaborationShare?.detach(activeTab,true);
  if (activeTab) {
    activeTab.content = state.original;
    activeTab.fixed = state.original;
    activeTab.isDirty = false;
    if (typeof renderTabsBar === 'function') renderTabsBar();
  }
  exitEdit();
  return true;
}

function exitEdit() {
  window.ReadMDInlineMath?.suspend();
  ++editorOpenEpoch;
  if (state.editing) rememberEditPosition();
  if (typeof switchEditAiToChatPanel === 'function') switchEditAiToChatPanel();
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  if (pvTimer) { clearTimeout(pvTimer); pvTimer = null; }
  cancelPvScrollSync();
  if (pvEditorEl) {
    pvEditorEl.removeEventListener('scroll', pvSyncFromEditor);
    pvEditorEl = null;
  }
  const pw = $('preview-wrap');
  if (pw) pw.classList.add('hidden');
  const mc = $('main-col');
  if (mc) mc.classList.remove('pv-left', 'pv-right', 'pv-bottom', 'pv-top', 'pv-auto-hidden', 'is-editing');
  pvLast = '';
  if (!state.editing) {
    $('edit-bar').classList.add('hidden');
    $('edit-area').classList.add('hidden');
    $('edit-wrap').classList.add('hidden');
    $('content').classList.remove('hidden');
    setEditBtn(_t('toolbar.edit') || '编辑');
    return;
  }
  const tab = getActiveTab();
  if (tab && cmView) { tab.editorState = cmView.state; tab.editorCompartments = cmCompartments; }
  destroyEditor();
  $('edit-bar').classList.add('hidden');
  $('edit-area').classList.add('hidden');
  $('edit-wrap').classList.add('hidden');
  $('content').classList.remove('hidden');
  state.editing = false;
  syncSearchMode();
  setEditBtn(_t('toolbar.edit') || '编辑');
  if (typeof updateUnloadGuard === 'function') updateUnloadGuard();
}

function documentSaveSnapshot(contentOverride = null) {
  const tab = getActiveTab();
  const recoveryKey = tab ? (tab.recoveryKey ||= ((tab.path ? 'file:' : 'draft:') + tab.id)) : '';
  return { tab, id: tab?.id, started: Date.now(), path: tab?.path || state.file, content: contentOverride ?? (state.editing ? getEditContent() : (tab?.content ?? state.fixed ?? state.original ?? '')),
    original: tab?.original ?? state.original ?? '', name: tab?.name || state.sourceName || 'document.md',
    encoding: tab?.encoding || state.encoding || 'utf-8', mtime: tab?.mtime || state.mtime || null,
    revision: tab?.revision || '', assets: tab?.webAssets || state.webAssets || [], recoveryKey };
}

async function commitDocumentSave(snapshot, path, result, options = {}) {
  const tab = snapshot.tab;
  if (!tab || !state.tabs.includes(tab)) return true;
  const active = getActiveTab() === tab;
  let draft = active && state.editing ? getEditContent() : (tab.content ?? snapshot.content);
  const unchanged = draft === snapshot.content;
  if (result.review && window.ReadMDReview) {
    ReadMDReview.saved(tab, result.review, snapshot.content, result.save_edits || result.asset_edits, result.review_edit_steps);
    draft = active && state.editing ? getEditContent() : (tab.content ?? snapshot.content);
  }
  const savedContent = typeof result.saved_content === 'string' ? result.saved_content : snapshot.content;
  if (unchanged && savedContent !== draft) {
    draft = savedContent;
    if (active && state.editing) {
      if (cmView) {
        const CM = window.ReadMDCodeMirror;
        const edits = result.save_edits || result.asset_edits;
        let editorEdits;
        let localized = Array.isArray(edits) && edits.length > 0;
        if (localized) {
          const parts = []; let cursor = 0;
          for (const edit of edits) {
            if (!Number.isInteger(edit.from) || !Number.isInteger(edit.to) || edit.from < cursor || edit.to < edit.from || edit.to > snapshot.content.length || typeof edit.insert !== 'string') { localized = false; break; }
            parts.push(snapshot.content.slice(cursor, edit.from), edit.insert); cursor = edit.to;
          }
          if (localized) { parts.push(snapshot.content.slice(cursor)); localized = parts.join('') === draft; }
          if (localized) {
            // Service ranges refer to persisted UTF-16 text. CodeMirror keeps
            // LF internally, including when getEditContent preserves CRLF.
            // Walk CRLF boundaries once, keeping save cost linear in source.
            const pairs=snapshot.content.matchAll(/\r\n/g);let next=pairs.next(),removed=0;
            const position=at=>{
              if(at>0&&snapshot.content[at-1]==='\r'&&snapshot.content[at]==='\n')throw Error('split line ending');
              while(!next.done&&next.value.index+2<=at){removed++;next=pairs.next();}
              return at-removed;
            };
            try{
              editorEdits=edits.map(edit=>({from:position(edit.from),to:position(edit.to),insert:edit.insert.replace(/\r\n?/g,'\n')}));
              localized=cmView.state.doc.toString()===snapshot.content.replace(/\r\n?/g,'\n');
            }catch(_){localized=false;}
          }
        }
        // This is the final continuation of the preceding content edit. The
        // documented composition event coalesces across asynchronous save I/O;
        // addToHistory:false would leave replaced paths behind during undo.
        cmView.dispatch({ changes: localized ? editorEdits : { from: 0, to: cmView.state.doc.length, insert: draft },
          annotations: result.review ? [CM.Transaction.userEvent.of('review.remote'), CM.Transaction.addToHistory.of(false)] : CM.Transaction.userEvent.of(localized ? 'input.type.compose' : 'save') });
      }
      else $('edit-area').value = draft;
    }
  }
  tab.path = path; tab.dir = String(path).replace(/[\\/][^\\/]*$/, '');
  tab.mode = 'file'; tab.isVirtual = false;
  tab.name = String(path).split(/[\\/]/).pop(); tab.title = tab.browserCopy && !options.retarget ? tab.title : tab.name;
  if (options.retarget) tab.browserCopy = false;
  tab.original = savedContent; tab.content = draft; tab.fixed = draft; tab.fixes = [];
  if (Array.isArray(result.saved_assets)) tab.webAssets = [...(result.source_assets || snapshot.assets), ...result.saved_assets].filter((asset,index,all)=>all.findIndex(a=>a.path===asset.path&&a.reference===asset.reference)===index);
  tab.isDirty = !unchanged; tab.mtime = result.mtime || 0; tab.revision = result.revision || ''; tab.encoding = snapshot.encoding;
  if (active) {
    state.file = path; state.dir = tab.dir; state.mode = 'file'; state.browserCopy = tab.browserCopy;
    state.sourceName = tab.name; state.original = savedContent; state.fixed = draft;
    state.mtime = tab.mtime; state.revision = tab.revision; state.encoding = tab.encoding;
    state.webAssets = tab.webAssets || [];
    if (options.retarget) { document.title = tab.name + ' - ReadMD'; setFileTitle(tab.name, true, path); addRecent(path); }
    if (options.exitAfterSave && unchanged) { exitEdit(); await renderActiveTab({ restoreScroll: true }); }
    else await renderActiveTab({ restoreScroll: true });
  }
  renderTabsBar(); updateUnloadGuard(); updateStatus();
  await window.ReadMDRecovery?.saved(snapshot, tab);
  await window.ReadMDCollaborationShare?.documentSaved(tab);
  showToast(window.i18n.t(unchanged ? 'storage.saved' : 'storage.savedEarlier'));
  if(result.math_recoveries>0)showToast(window.i18n.t('storage.recoveryAvailable',{count:result.math_recoveries}),6000);
  else if(result.migration_diagnostics?.length)showToast(window.i18n.t('formula.metadataInvalid'),6000);
  return !options.exitAfterSave || (active && unchanged);
}

async function saveEdit(options = {}) {
  if (!state.editing) return false;
  const tab=getActiveTab(),view=cmView;
  let mathKept=false;
  if (window.ReadMDInlineMath && !await ReadMDInlineMath.commit({focus:false})) {
    if(!await ReadMDInlineMath.flush())return false;
    mathKept=true;
  }
  if(getActiveTab()!==tab||cmView!==view||!state.editing)return false;
  const saved=await window.ReadMDTask.run('document-save', () => saveEditOnce(options), { trigger: ['edit-save', 'btn-saveas'] });
  if(mathKept&&saved)ReadMDRecovery.mathKept();
  return saved;
}

async function saveEditOnce(options = {}) {
  const tab = getActiveTab();
  const reviewSession = window.ReadMDReview ? await ReadMDReview.prepareSave(tab) : null;
  if (reviewSession === false) return false;
  if (getActiveTab() !== tab || !state.editing) { window.ReadMDReview?.finishSave(tab); return false; }
  const snapshot = documentSaveSnapshot();
  snapshot.review_session = reviewSession; snapshot.reviewPrepared = true;
  if (!snapshot.path) {
    try { return await saveAsSnapshot(snapshot, options); }
    finally { window.ReadMDReview?.finishSave(tab); }
  }
  const write = async () => {
    // Use one acknowledgement shape for native and browser editing. The API is the Rust writer in both.
    const response = await apiFetch('/api/save', { method: 'POST', headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ path: snapshot.path, content: snapshot.content, encoding: snapshot.encoding,
        expected_mtime: snapshot.mtime, expected_revision: snapshot.revision || null, assets: snapshot.assets,
        review_session: snapshot.review_session || undefined }) });
    const result = await response.json();
    if (!response.ok && !result.conflict && result.error_code !== 'encoding_unrepresentable') throw new Error(result.error || 'HTTP ' + response.status);
    return result;
  };
  try {
    let result = await write();
    if (result.error_code === 'encoding_unrepresentable') {
      if (!await confirmAction({ title: window.i18n.t('dialog.encodingTitle'), message: window.i18n.t('dialog.encodingMessage', { encoding: snapshot.encoding, char: result.char || '' }),
        confirmText: window.i18n.t('dialog.encodingUseUtf8'), cancelText: window.i18n.t('common.cancel') })) return false;
      snapshot.encoding = 'utf-8'; result = await write();
    }
    if (result.ok === true) return await commitDocumentSave(snapshot, snapshot.path, result, options);
    if (result.conflict) {
      if (getActiveTab() !== snapshot.tab) { showToast(window.i18n.t('storage.conflictBackground')); return false; }
      const action = await promptSaveConflict();
      if (action === 'save-as') return await saveAsSnapshot(snapshot, options);
      if (action === 'reload' && getActiveTab() === snapshot.tab) {
        // Preserve the draft before an explicit destructive reload.
        const view = cmView, latest = getEditContent();
        if (!await window.ReadMDRecovery?.checkpoint('conflict_reload', snapshot.tab)) return false;
        if (getActiveTab() !== snapshot.tab || !state.editing || cmView !== view || getEditContent() !== latest) return false;
        exitEdit(); await loadFile(snapshot.path, { force: true, discardConfirmed: true }); return !snapshot.tab.isDirty;
      }
      return false;
    }
    throw new Error(result.error || window.i18n.t('audit.invalidResponse'));
  } catch (error) { showToast(window.i18n.t('toast.saveFailed') + error.message); return false; }
  finally { window.ReadMDReview?.finishSave(tab); }
}

function promptSaveConflict() {
  return new Promise(resolve => {
    const modal = $('save-conflict-modal');
    if (!modal) {
      resolve('cancel');
      return;
    }
    let opener = document.activeElement;
    if (!(opener instanceof HTMLElement) || !opener.isConnected || opener === document.body) {
      opener = $('edit-save');
    }
    modal.classList.remove('hidden');
    const reload = $('save-conflict-reload');
    const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
    reload.textContent = `${_t('toolbar.reload') || 'Reload'} (${_t('dialog.dontSave') || 'Do not save'})`;
    const cancel = $('save-conflict-cancel');
    setTimeout(() => cancel?.focus(), 20);

    const finish = action => {
      modal.classList.add('hidden');
      $('save-conflict-save-as').onclick = null;
      $('save-conflict-reload').onclick = null;
      $('save-conflict-cancel').onclick = null;
      modal.removeEventListener('click', onBackdrop);
      document.removeEventListener('keydown', onKey);
      resolve(action);
      setTimeout(() => {
        if (opener instanceof HTMLElement && opener.isConnected) opener.focus({ preventScroll: true });
      }, 60);
    };
    const onBackdrop = event => { if (event.target === modal) finish('cancel'); };
    const onKey = event => {
      if (event.key === 'Escape') { event.preventDefault(); finish('cancel'); }
    };
    $('save-conflict-save-as').onclick = () => finish('save-as');
    $('save-conflict-reload').onclick = () => finish('reload');
    cancel.onclick = () => finish('cancel');
    modal.addEventListener('click', onBackdrop);
    document.addEventListener('keydown', onKey);
  });
}

async function saveAs(contentOverride = null) {
  if (getActiveTab()?.mode === 'office-preview') { showToast(window.i18n.t('toast.noEditableContent')); return false; }
  if(state.editing&&window.ReadMDInlineMath){
    const tab=getActiveTab(),view=cmView;
    if(typeof contentOverride!=='string')await ReadMDInlineMath.commit({focus:false});
    if(!await ReadMDInlineMath.flush()||getActiveTab()!==tab||cmView!==view)return false;
  }
  // DOM event listeners pass a MouseEvent, which is not document content.
  const snapshot = documentSaveSnapshot(typeof contentOverride === 'string' ? contentOverride : null);
  return window.ReadMDTask.run('document-save', () => saveAsSnapshot(snapshot, { retarget: true }), { trigger: ['edit-save', 'btn-saveas'] });
}

async function saveAsSnapshot(snapshot, options = {}) {
  if (snapshot.tab?.mode === 'office-preview') return false;
  if (!snapshot.reviewPrepared && window.ReadMDReview) {
    const reviewSession = await ReadMDReview.prepareSave(snapshot.tab, snapshot.content);
    if (reviewSession === false) return false;
    snapshot.review_session = reviewSession; snapshot.reviewPrepared = true;
  }
  const suggested = String(snapshot.name || 'document.md').replace(/[\\/]/g, '_');
  if (!hasPy) {
    const blob = new Blob([snapshot.content], { type: 'text/markdown;charset=utf-8' });
    if (window.READMD_MOBILE && typeof window.ReadMDNativeSaveDocument !== 'function') {
      window.ReadMDReview?.finishSave(snapshot.tab);
      showToast(window.i18n.t('toast.saveFailed') + window.i18n.t('audit.invalidResponse'));
      return false;
    }
    if (typeof window.ReadMDNativeSaveDocument === 'function') {
      try {
        await window.ReadMDRecovery?.flush();
        if (snapshot.assets?.length) {
          const asset = snapshot.assets[0];
          const name = String(asset?.reference || asset?.path || '…').split(/[\\/]/).pop();
          throw new Error(window.i18n.t('warn.asset_copy_failed', { name }));
        }
        const outcome = await window.ReadMDNativeSaveDocument(blob, suggested);
        if (!outcome || outcome.canceled) return false;
        if (outcome.saved !== true || outcome.exportedCopy !== true) throw new Error(window.i18n.t('audit.invalidResponse'));
        showToast(window.i18n.t('toast.exportSuccess') + ' · ' + window.i18n.t('storage.draftKept'));
        // Exporting a copy does not change this tab's identity, dirty state, or recovery snapshot.
        return !options.exitAfterSave;
      } catch (error) { showToast(window.i18n.t('toast.saveFailed') + error.message); return false; }
      finally { window.ReadMDReview?.finishSave(snapshot.tab); }
    }
    const a = document.createElement('a'); a.href = URL.createObjectURL(blob); a.download = suggested;
    a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 3000);
    await window.ReadMDRecovery?.flush();
    showToast(window.i18n.t('storage.downloadDraft'));
    // A download request is not proof that a file was written. Keep the dirty document and its recovery copy.
    window.ReadMDReview?.finishSave(snapshot.tab);
    return !options.exitAfterSave;
  }
  try {
    const outcome = await py.save_as(snapshot.content, suggested, snapshot.assets, { result: true,
      dir: snapshot.tab?.dir || '', base_dir: snapshot.tab?.dir || '', encoding: snapshot.path ? snapshot.encoding : 'utf-8',
      blocked_paths: state.tabs.filter(tab => tab !== snapshot.tab && tab.path).map(tab => tab.path),
      review_session: snapshot.review_session || undefined });
    if (!outcome || outcome.canceled) return false;
    const result = typeof outcome === 'string' ? { ok: true, path: outcome } : outcome;
    if (result.ok !== true || !result.path) throw new Error(result.error || window.i18n.t('audit.invalidResponse'));
    if (!result.mtime) {
      const response = await apiFetch('/api/file?p=' + encodeURIComponent(result.path) + '&meta=1');
      if (response.ok) Object.assign(result, await response.json(), { path: result.path });
    }
    if (!snapshot.path) snapshot.encoding = 'utf-8';
    const committed = await commitDocumentSave(snapshot, result.path, result, { ...options, retarget: true });
    if (result.warns?.length) showToast(result.warns.join('\n'), 6000);
    return committed;
  } catch (error) {
    if (error.details?.error_code === 'encoding_unrepresentable' && snapshot.encoding !== 'utf-8') {
      if (await confirmAction({ title: window.i18n.t('dialog.encodingTitle'), message: window.i18n.t('dialog.encodingMessage', { encoding: snapshot.encoding, char: error.details.char || '' }),
        confirmText: window.i18n.t('dialog.encodingUseUtf8'), cancelText: window.i18n.t('common.cancel') })) {
        snapshot.encoding = 'utf-8'; return await saveAsSnapshot(snapshot, options);
      }
      return false;
    }
    const message = error.message === 'target_open_in_another_tab' ? window.i18n.t('storage.targetOpen') : error.message;
    showToast(window.i18n.t('toast.saveFailed') + message); return false;
  } finally { window.ReadMDReview?.finishSave(snapshot.tab); }
}

// Older callers use this name. AI copies now use the same explicit Save As workflow as any unsaved document.
async function autoSaveAiCopyTab(tab, options = {}) {
  if (getActiveTab() !== tab) return false;
  return saveAsSnapshot(documentSaveSnapshot(options.content ?? null), options);
}
window.autoSaveAiCopyTab = autoSaveAiCopyTab;
