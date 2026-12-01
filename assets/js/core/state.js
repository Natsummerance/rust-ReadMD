'use strict';
/* ============================================================
   ReadMD Core - State & Basic Utilities
   ============================================================ */

const $ = id => document.getElementById(id);

function preferredScrollBehavior() {
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth';
}

let py = (window.pywebview && window.pywebview.api) ? window.pywebview.api : null;
let hasPy = !!py;
const moduleLoadRequests = Object.create(null);

/* pywebview 桥接注入可能晚于页面脚本执行（低配机实测晚 ~1s）。
   启动前短暂等待桥接，确保 report_ready / 托盘打开 / 单实例控制轮询可用。 */
function bindPy() {
  if (!hasPy && window.pywebview && window.pywebview.api) {
    py = window.pywebview.api;
    hasPy = true;
  }
  return hasPy;
}

// The embedded mobile server authenticates this origin before marking it.
window.READMD_MOBILE = document.querySelector('meta[name="readmd-mobile-host"]')?.content === '1';
if (window.READMD_MOBILE) window.READMD_ENGINE = 'rust';

const APP_TOKEN = document.querySelector('meta[name="readmd-app-token"]')?.content || null;
// The local strict-mode API uses the same process token as the app gate.
// Read the CSP-safe meta bootstrap; an explicit LAN token still takes priority.
const LAN_TOKEN = window.LAN_TOKEN || APP_TOKEN || null;
const IS_STARTUP_PROBE = document.querySelector('meta[name="readmd-startup-probe"]')?.content === '1' || !!window.__STARTUP_PROBE__;
window.__STARTUP_PROBE__ = IS_STARTUP_PROBE;

function apiFetch(url, opts) {
  opts = opts || {};
  if (LAN_TOKEN) {
    opts.headers = Object.assign({}, opts.headers || {}, { 'X-ReadMD-Token': LAN_TOKEN });
  }
  if (APP_TOKEN) {
    opts.headers = Object.assign({}, opts.headers || {}, { 'X-ReadMD-App-Token': APP_TOKEN });
  }
  return fetch(url, opts);
}

const MD_RE = /\.(md|markdown|mdown|mkd|mdx|txt)$/i;
const TEXT_CODE_RE = /\.(md|markdown|mdown|mkd|mdx|txt|toml|ya?ml|json[5c]?|ini|cfg|conf|config|env|properties|xml|plist|inf|bat|cmd|ps1|psm1|sh|bash|zsh|fish|vbs|py|m?js|c?js|tsx?|jsx|c|cpp|h|hpp|cc|cxx|cs|java|kts?|rs|go|rb|php|swift|lua|r|m|dart|sql|dockerfile|makefile|gradle|html?|css|scss|sass|less|vue|svelte|log|out|err|diff|patch|gitignore|gitattributes|editorconfig|npmrc|rst|asciidoc|adoc|bib|csv|tsv)$/i;
const CONVERT_BINARY_RE = /\.(docx?|pptx?|xlsx?|pdf|epub|mobi|rtf|odt)$/i;
const IMG_RE = /\.(png|jpe?g|bmp|webp|gif|tiff?)$/i;
const CONVERT_EXTS = ['.docx', '.doc', '.pptx', '.ppt', '.xlsx', '.xls', '.pdf', '.html', '.htm', '.epub', '.mobi', '.rtf', '.odt', '.csv', '.tsv', '.json', '.xml', '.yaml', '.yml', '.rst', '.tex', '.latex', '.toml', '.ini', '.bat', '.ps1', '.py', '.log', '.sql'];

const state = {
  tabs: [],            // 多标签列表：{ id, mode, source, path, dir, name, title, content, original, fixed, fixes, stats, size, mtime, encoding, webAssets, isDirty, scrollPos, isVirtual }
  activeTabId: null,   // 当前活动标签 ID
  file: null,          // 当前真实文件路径（虚拟文档为 null）
  dir: null,
  mtime: 0,
  size: 0,
  encoding: '',
  fixes: [],
  stats: null,
  original: '',
  fixed: '',
  mode: 'welcome',     // file | virtual | welcome
  source: '',          // file | convert | ocr | url | clipboard
  sourceName: '',
  webAssets: [],       // 网页图片临时资源；另存时复制到 <文档名>.assets
  theme: 'auto',
  fontSize: 100,
  lineWidth: 860,
  readingFont: 'sans',      // reader lane: sans | serif
  readingWidth: 'normal',   // narrow | normal | wide
  readingLeading: 'normal', // compact | normal | relaxed
  readingHeadingColor: 'default',
  readingBoldColor: 'default',
  aiPanelWidth: 432,
  autoReload: true,
  closeToTray: true,
  history: [],
  histIdx: -1,
  scrollPos: {},
  currentMarks: [],
  searchIndex: 0,
  lastQuery: '',
  folder: null,
  folderFiles: [],
  modules: {},         // convert/ocr/web -> idle|loading|ready|error|disabled
  win7: false,         // Win7 版：功能裁剪与固定版运行时
  modulesStarted: false,
  editing: false,
  busyCount: 0,
  ai: {
    config: null, providers: [], busy: false, aborter: null, raw: '',
    templates: [], templateId: '', skillDraft: null, messages: [], sessionId: null, sessions: [],
    usage: null, sessUsage: { prompt_tokens: 0, completion_tokens: 0, total_tokens: 0 },
  },
  pvLayout: 'right', pvSync: true, pvSplitX: 50, pvSplitY: 46,
  export: {
    fmt: 'pdf', defaults: null, presets: {}, custom: {}, options: null, last: null, ready: false,
  },
  pagination: {
    enabled: false,       // 是否为超长文档并激活分页逻辑
    mode: 'paged',        // 'paged' | 'continuous'
    pages: [],            // [{ index, title, startLine, endLine, content, headingIds }]
    currentPage: 0,       // 当前页码 (0-indexed)
    totalPages: 0,
    allHeadings: [],      // 全文大纲目录项 [{ id, text, level, pageIndex }]
    rawContent: '',       // 原始全文内容备份
  },
};
window.state = state;

function knowledgeWorkspaceRoot() {
  const clean = value => String(value || '').replace(/\\/g, '/').replace(/\/$/, '');
  const folder = clean(state.folder), file = clean(state.file);
  // An externally opened file may be outside the folder currently displayed
  // in the sidebar. Scope its links to its own directory in that case.
  const insensitive = /^[A-Za-z]:\//.test(file);
  const inside = folder && file && (insensitive ? file.toLowerCase().startsWith(folder.toLowerCase() + '/') : file.startsWith(folder + '/'));
  return inside || !file ? (state.folder || state.dir || '') : (state.dir || '');
}


/* ---------------- 工具 ---------------- */

function showToast(msg, ms) {
  const t = $('toast');
  if (window.i18n && typeof msg === 'string') {
    msg = window.i18n.t(msg);
  }
  t.textContent = msg;
  t.classList.remove('hidden');
  clearTimeout(showToast._t);
  showToast._t = setTimeout(() => t.classList.add('hidden'), ms || 2600);
}


/* 接口消息本地化：error.<code> → note.<code> → 服务端原文 → fallbackKey。
   i18n.t 找不到键时原样返回键名，所以要和键名比较。 */
function apiMessage(d, fallbackKey) {
  const t = (k, p) => (window.i18n ? window.i18n.t(k, p) : k);
  const tr = (k, p) => { const s = t(k, p); return s && s !== k ? s : ''; };
  d = d || {};
  if (d.error_code) {
    const s = tr('error.' + d.error_code) || (d.reason ? tr('convert.reason.' + d.reason) : '');
    if (s) return s;
    if(String(d.error_code).startsWith('diagram_')&&typeof diagramErrorKey==='function')return tr(diagramErrorKey(d.error_code))||tr(fallbackKey);
  }
  if (d.note_code) { const s = tr('note.' + d.note_code); if (s) return s; }
  const documentOperationErrors = {
    office_preview_expired: 'error.preview_expired',
    office_preview_changed: 'mediaTranscribe.sourceChanged',
    document_operation_busy: 'error.review_save_in_progress',
    document_operation_missing: 'error.file_not_found',
    document_operation_identity_changed: 'error.review_save_conflict',
    document_operation_revision_changed: 'error.review_save_conflict',
    document_operation_target_exists: 'convert.existsTitle',
    rename_revision_conflict: 'error.review_save_conflict',
    rename_unsaved_review: 'toast.renameBlockedEdit',
    rename_recovery_pending: 'error.review_needs_recovery',
    document_operation_unsupported: 'review.persistenceFailed',
    document_operation_lock: 'review.persistenceFailed',
    document_operation_storage: 'review.persistenceFailed',
  };
  const documentKey = documentOperationErrors[d.error_code || d.code];
  if (documentKey) return tr(documentKey) || tr(fallbackKey);
  const svgErrors={svg_unsafe:'reader.diagramInvalidInput',svg_invalid:'reader.diagramInvalidInput',svg_budget:'reader.diagramInputTooLarge',svg_engine_unavailable:'reader.diagramDependencyMissing',svg_render_failed:'reader.diagramRenderFailed'};
  const svgKey=svgErrors[d.error_code||d.error];if(svgKey)return tr(svgKey)||tr(fallbackKey);
  // Keep export/preview failures actionable as well as inline validation.
  // Also understand old kernels' legacy error field during upgrades.
  const mathErrors = {
    math_invalid_source:'formula.invalid', math_invalid_property:'formula.invalid', math_invalid_xml:'formula.invalid',
    math_unsupported_version:'formula.unsupportedVersion', math_budget:'error.math_budget',
    math_unsupported_extension:'error.math_unsupported_extension',
    math_document_defaults_conflict:'error.math_document_defaults_conflict'
  };
  const mathKey = mathErrors[d.error_code || d.error];
  if (mathKey) return tr(mathKey) || tr(fallbackKey);
  if (typeof d.error === 'string' && d.error) return d.error;
  if (typeof d.note === 'string' && d.note) return d.note;
  return fallbackKey ? (tr(fallbackKey) || '') : '';
}

/* 导出警告：优先按 warn_items 的代码本地化，否则用原文。 */
function warnMessages(d) {
  const t = (k, p) => (window.i18n ? window.i18n.t(k, p) : k);
  const items = Array.isArray(d && d.warn_items) ? d.warn_items : null;
  if (!items) return ((d && d.warns) || []).map(String);
  return items.map(w => {
    const k = 'warn.' + w.code;
    const s = w.code && w.code !== 'other' ? t(k, w.params || {}) : '';
    return s && s !== k ? s : String(w.text || '');
  });
}

function setProgress(p) {
  const el = $('progress');
  el.style.width = p + '%';
  if (p >= 100) setTimeout(() => { el.style.width = '0'; }, 400);
}

function busy(on) {
  state.busyCount = Math.max(0, state.busyCount + (on ? 1 : -1));
  $('busy').classList.toggle('hidden', state.busyCount === 0);
}

function saveLastFile(path) {
  localStorage.setItem('readmd-last', path);
  if (hasPy) {
    try { py.save_settings({ last: path }); } catch (e) { /* ignore */ }
  }
}

function afterRender() {
  startModules();
  if (typeof updateAiContextStrip === 'function') updateAiContextStrip();
  if (window.ReadMDGraph && typeof window.ReadMDGraph.updateVisibility === 'function') {
    window.ReadMDGraph.updateVisibility();
  }
  if (window.ReadMDGraph && typeof window.ReadMDGraph.refreshBacklinks === 'function' && state && state.file) {
    window.ReadMDGraph.refreshBacklinks(state.file);
  } else if (!state || state.mode === 'welcome') {
    if (window.ReadMDGraph && typeof window.ReadMDGraph.updateVisibility === 'function') {
      window.ReadMDGraph.updateVisibility(false);
    }
  }
}

function installAssoc() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  if (!hasPy) { showToast(_t('toast.assocBrowserNotice')); return; }
  py.install_association().then(ok => {
    showToast(ok === true || ok?.ok === true ? _t(ok?.all_default ? 'toast.assocSuccess' : 'window.assocChoose') : _t('toast.assocFailed', { error: ok?.error || ok?.error_code || ok }));
  }).catch(e => showToast(_t('toast.assocFailed', { error: e.message })));
}

