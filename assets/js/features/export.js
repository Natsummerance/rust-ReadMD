'use strict';
/* ============================================================
   ReadMD Features - Document Export Console & High-Fidelity Preview
   ============================================================ */

/* ---------------- 导出面板（PDF / DOCX / HTML + 样式定制） ---------------- */

const EXPORT_FONTS = ['MicrosoftYaHei', 'SimHei', 'SimSun', 'KaiTi', 'DengXian', 'Arial'];
const EXPORT_MONO = ['Consolas', 'Courier New', 'SimHei'];
const EXPORT_ALIGNS = ['left', 'center', 'right', 'justify'];
const EXPORT_PAGES = ['A3', 'A4', 'A5', 'B5', 'Letter', 'Legal', 'Custom'];
let exportNumberingControl = null;

function getExportPresetNames() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const lang = window.i18n?.currentLang || 'en';
  return {
    minimal: _t('export.presetMinimal') || '',
    classic: _t('export.presetClassic') || '',
    business: _t('export.presetBusiness') || '',
    ...Object.fromEntries((state.export.catalog || []).map(p => [p.id, p.names?.[lang] || p.names?.en || _t(p.label)]))
  };
}

function getExportSections() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const tableOptions = { title: _t('export.secTable') || '', fmts: ['pdf', 'docx', 'html', 'epub'], fields: [
      { k: 'table.style', label: _t('export.tableStyle'), type: 'select', opts: [['grid', _t('export.tableGrid')], ['three-line', _t('export.tableThreeLine')]] },
      { k: 'table.headerBg', label: _t('export.tableHeaderBg') || '', type: 'color' },
      { k: 'table.headerColor', label: _t('export.tableHeaderColor') || '', type: 'color' },
      { k: 'table.headerBold', label: _t('export.tableHeaderBold') || '', type: 'checkbox' },
      { k: 'table.borderColor', label: _t('export.tableBorderColor') || '', type: 'color' },
      { k: 'table.borderWidth', label: _t('export.tableBorderWidth') || '', type: 'number', min: 0, max: 3, step: 0.25 },
      { k: 'table.banded', label: _t('export.tableBanded') || '', type: 'checkbox' },
      { k: 'table.bandColor', label: _t('export.tableBandColor') || '', type: 'color' },
      { k: 'table.cellSize', label: _t('export.tableCellSize') || '', type: 'number', min: 7, max: 16 },
      { k: 'table.cellPadding', label: _t('export.tableCellPadding') || '', type: 'number', min: 0, max: 20 },
      { k: 'table.align', label: _t('export.align') || '', type: 'select', opts: [['left', _t('export.alignLeft') || ''], ['center', _t('export.alignCenter') || ''], ['right', _t('export.alignRight') || ''], ['justify', _t('export.alignJustify') || '']] },
      { k: 'table.widthPct', label: _t('export.tableWidthPct') || '', type: 'number', min: 50, max: 100 },
    ]};
  const sections = [
    /* --- EPUB 电子书专属参数 --- */
    { title: _t('export.secEpubMeta') || '', fmts: ['epub'], fields: [
      { k: 'epub.title', label: _t('export.epubTitle') || '', type: 'text', full: true },
      { k: 'epub.author', label: _t('export.epubAuthor') || '', type: 'text' },
      { k: 'epub.publisher', label: _t('export.epubPublisher') || '', type: 'text' },
      { k: 'epub.isbn', label: _t('export.epubIsbn') || '', type: 'text' },
      { k: 'epub.cover', label: _t('export.coverPage') + ' · ' + _t('editor.image'), type: 'asset', full: true },
      { k: 'epub.language', label: _t('export.epubLanguage') || '', type: 'select', default: '', opts: [
        ['', _t('pm.inherit')],
        ['zh-CN', '简体中文 (zh-CN)'], ['en', 'English (en)'], ['ja', '日本語 (ja)'], ['zh-TW', '繁體中文 (zh-TW)'], ['fr', 'Français (fr)'], ['de', 'Deutsch (de)'], ['es', 'Español (es)']
      ]},
      { k: 'epub.splitLevel', label: _t('export.epubSplitLevel') || '', type: 'select', opts: [
        ['h1', _t('export.epubSplitH1') || ''],
        ['h2', _t('export.epubSplitH2') || ''],
        ['none', _t('export.epubSplitNone') || '']
      ], full: true },
    ]},
    { title: _t('export.secEpubStyle') || '', fmts: ['epub'], fields: [
      { k: 'epub.fontSize', label: _t('export.bodySize') || '', type: 'number', min: 6, max: 72, step: 'any' },
      { k: 'epub.lineHeight', label: _t('export.lineHeight') || '', type: 'number', min: 1, max: 5, step: 'any' },
      { k: 'epub.marginV', label: _t('export.epubMarginV') || '', type: 'number', min: 0, max: 40, step: 'any' },
      { k: 'epub.marginH', label: _t('export.epubMarginH') || '', type: 'number', min: 0, max: 40, step: 'any' },
    ]},

    /* --- LaTeX 学术源码专属参数 --- */
    { title: _t('export.secLatexDoc') || '', fmts: ['tex'], fields: [
      { k: 'tex.docClass', label: _t('export.latexDocClass') || '', type: 'select', opts: [
        ['ctexart', 'ctexart'],
        ['article', 'article'],
        ['ctexrep', 'ctexrep'],
        ['report', 'report'],
        ['book', 'book'],
        ['beamer', 'beamer']
      ], full: true },
      { k: 'tex.fontSize', label: _t('export.latexFontSize') || '', type: 'select', opts: [
        ['10pt', '10pt'], ['11pt', '11pt'], ['12pt', '12pt']
      ]},
      { k: 'tex.paperSize', label: _t('export.pageSize') || '', type: 'select', opts: [
        ['a4paper', 'A4'], ['letterpaper', 'US Letter']
      ]},
      { k: 'tex.margin', label: _t('export.latexMargin') || '', type: 'select', opts: [
        ['2.5cm', '2.5 cm'], ['1in', '1 in'], ['2cm', '2.0 cm'], ['3cm', '3.0 cm']
      ]},
      { k: 'tex.bibEngine', label: _t('export.latexBibEngine') || '', type: 'select', opts: [
        ['biblatex', 'BibLaTeX'], ['natbib', 'Natbib'], ['bibtex', 'BibTeX']
      ]},
      { k: 'tex.useCtex', label: _t('export.latexUseCtex') || '', type: 'checkbox' },
    ]},

    /* --- PDF / DOCX 页面与版式 --- */
    { title: _t('export.secPage') || '', fmts: ['pdf', 'docx'], fields: [
      { k: 'page.size', label: _t('export.pageSize') || '', type: 'select', opts: EXPORT_PAGES },
      { k: 'page.width', label: _t('export.customWidth'), type: 'number', min: 80, max: 600 },
      { k: 'page.height', label: _t('export.customHeight'), type: 'number', min: 80, max: 600 },
      { k: 'page.orientation', label: _t('export.pageOrientation') || '', type: 'select', opts: [['portrait', _t('export.portrait') || ''], ['landscape', _t('export.landscape') || '']] },
      { k: 'page.marginTop', label: _t('export.marginTop') || '', type: 'number', min: 0, max: 60 },
      { k: 'page.marginRight', label: _t('export.marginRight') || '', type: 'number', min: 0, max: 60 },
      { k: 'page.marginBottom', label: _t('export.marginBottom') || '', type: 'number', min: 0, max: 60 },
      { k: 'page.marginLeft', label: _t('export.marginLeft') || '', type: 'number', min: 0, max: 60 },
      { k: 'page.columns', label: _t('export.columns'), type:'number', min:1, max:3, step:1, engines:['typst'], default:1 },
      { k: 'page.columnGap', label: _t('export.columnGap'), type:'number', min:1, max:30, engines:['typst'], default:8 },
      { k: 'page.gutter', label: _t('export.bindingGutter'), type:'number', min:0, max:40, engines:['typst'], default:0 },
      { k: 'page.mirrorMargins', label: _t('export.mirrorMargins'), type:'checkbox', engines:['typst'], default:false },
    ]},
    { title: _t('export.secCoverToc') || '', fmts: ['pdf', 'docx', 'epub'], fields: [
      { k: 'cover.enabled', label: _t('export.enableCover') || '', type: 'checkbox' },
      { k: 'cover.title', label: _t('export.coverTitle') || '', type: 'text', full: true },
      { k: 'cover.subtitle', label: _t('export.coverSubtitle') || '', type: 'text', full: true },
      { k: 'cover.date', label: _t('export.coverDate') || '', type: 'text' },
      { k: 'cover.align', label: _t('export.coverAlign') || '', type: 'select', opts: [['center', _t('export.alignCenter') || ''], ['left', _t('export.alignLeft') || ''], ['right', _t('export.alignRight') || '']] },
      { k: 'toc.enabled', label: _t('export.toc'), type: 'checkbox', fmts: ['pdf', 'docx'] },
      { k: 'toc.depth', label: _t('export.tocDepth'), type:'number', min:1, max:6, step:1, fmts:['pdf','docx','epub'], engines:['typst'], default:3 },
      { k: 'toc.leader', label: _t('export.tocLeader'), type:'select', opts:[['dot','···'],['hyphen','– – –'],['underscore','___'],['none',_t('presentation.transitionNone')]], fmts:['pdf','docx'], engines:['typst'], default:'dot' },
    ]},
    { title: _t('export.secTypography') || '', fmts: ['pdf', 'docx', 'html', 'epub', 'tex', 'presentation'], fields: [
      { k: 'typography.font', label: _t('export.bodyFont') || '', type: 'select', opts: EXPORT_FONTS.map(f => [f, f]) },
      { k: 'typography.size', label: _t('export.bodySize') || '', type: 'number', min: 8, max: 20, fmts: ['pdf','docx','html'] },
      { k: 'typography.lineSpacing', label: _t('export.lineHeight') || '', type: 'lineSpacing', full: true },
      { k: 'typography.trackingPt', label: _t('export.trackingPt') || '', type: 'tracking' },
      { k: 'typography.baselineShiftPt', label: _t('export.baselineShiftPt') || '', type: 'baseline' },
      { k: 'typography.spacing', label: _t('export.paragraphSpacing') || '', type: 'number', min: 0, max: 30 },
      { k: 'typography.firstLineIndent', label: _t('export.firstLineIndent'), type: 'number', min: 0, max: 30 },
      { k: 'typography.color', label: _t('export.bodyColor') || '', type: 'color' },
      { k: 'typography.align', label: _t('export.align') || '', type: 'select', opts: [['left', _t('export.alignLeft') || ''], ['center', _t('export.alignCenter') || ''], ['right', _t('export.alignRight') || ''], ['justify', _t('export.alignJustify') || '']] },
      { k: 'typography.widowControl', label: _t('export.widowControl'), type:'checkbox', fmts:['pdf','docx','html','epub'], engines:['typst'], default:true },
      { k: 'typography.keepLines', label: _t('export.keepLines'), type:'checkbox', fmts:['pdf','docx','html','epub'], engines:['typst'], default:false },
      { k: 'footnotes.position', label: _t('export.notePlacement'), type:'select', opts:[['page',_t('export.noteFootnotes')],['document',_t('export.noteEndnotes')]], fmts:['pdf','docx','epub'], engines:['typst'], default:'page' },
      { k: 'footnotes.title', label: _t('export.noteTitle'), type:'text', fmts:['pdf','epub'], engines:['typst'], default:_t('export.noteEndnotes') },
      { k: 'footnotes.size', label: _t('export.footnoteSize'), type:'number', min:6, max:24, step:.5, fmts:['pdf','docx','epub'], engines:['typst'], default:9 },
      { k: 'footnotes.lineHeight', label: _t('export.footnoteLineHeight'), type:'number', min:1, max:3, step:.1, fmts:['pdf','docx','epub'], engines:['typst'], default:1 },
      { k: 'footnotes.numberFormat', label: _t('export.footnoteNumberFormat'), type:'select', opts:[['decimal','1, 2, 3'],['lowerRoman','i, ii, iii'],['upperRoman','I, II, III'],['lowerLetter','a, b, c'],['upperLetter','A, B, C']], fmts:['pdf','docx','epub'], engines:['typst'], default:'decimal' },
      { k: 'footnotes.start', label: _t('export.noteStart'), type:'number', min:1, max:9999, step:1, fmts:['pdf','docx','epub'], engines:['typst'], default:1 },
      { k: 'footnotes.restart', label: _t('export.noteRestart'), type:'select', opts:[['continuous',_t('export.noteRestartContinuous')],['section',_t('export.noteRestartSection')],['page',_t('export.noteRestartPage')]], fmts:['pdf','docx','epub'], engines:['typst'], default:'continuous' },
      { k: 'footnotes.separator', label: _t('export.noteSeparator'), type:'select', opts:[['line',_t('export.noteSeparatorLine')],['none',_t('export.noteSeparatorNone')]], fmts:['pdf','docx','epub'], engines:['typst'], default:'line' },
      { k: 'footnotes.continuationSeparator', label: _t('export.noteContinuationSeparator'), type:'select', opts:[['line',_t('export.noteSeparatorLine')],['none',_t('export.noteSeparatorNone')]], fmts:['docx'], default:'line' },
      { k: 'footnotes.continuationNotice', label: _t('export.noteContinuationNotice'), type:'text', fmts:['docx'], default:'', maxLength:120 },
      { k: 'footnotes.longNote', label: _t('export.noteLongNote'), type:'select', opts:[['split',_t('export.noteLongNoteSplit')],['keepParagraphs',_t('export.noteLongNoteKeepParagraphs')]], fmts:['pdf','docx','epub'], engines:['typst'], default:'split' },
    ]},
    { title: _t('export.secHeadings') || '', fmts: ['pdf', 'docx', 'html', 'epub'], headingRows: true },
    tableOptions,
    { title: _t('export.secCode') || '', fmts: ['pdf', 'docx', 'html', 'epub'], fields: [
      { k: 'code.bg', label: _t('export.codeBg') || '', type: 'color' },
      { k: 'code.color', label: _t('export.codeColor') || '', type: 'color' },
      { k: 'code.font', label: _t('export.codeFont') || '', type: 'select', opts: EXPORT_MONO.map(f => [f, f]) },
      { k: 'code.size', label: _t('export.codeSize') || '', type: 'number', min: 6, max: 16 },
      { k: 'code.borderColor', label: _t('export.codeBorderColor') || '', type: 'color' },
      { k: 'code.borderWidth', label: _t('export.codeBorderWidth') || '', type: 'number', min: 0, max: 3, step: 0.25 },
      { k: 'code.rounded', label: _t('export.codeRounded') || '', type: 'checkbox', fmts: ['html','epub'] },
    ]},
    { title: _t('export.secQuoteLink') || '', fmts: ['pdf', 'docx', 'html', 'epub'], fields: [
      { k: 'quote.barColor', label: _t('export.quoteBarColor') || '', type: 'color' },
      { k: 'quote.bg', label: _t('export.quoteBg') || '', type: 'color' },
      { k: 'quote.color', label: _t('export.quoteColor') || '', type: 'color' },
      { k: 'link.color', label: _t('export.linkColor') || '', type: 'color' },
      { k: 'hr.color', label: _t('export.hrColor') || '', type: 'color' },
    ]},
    { title: _t('export.secFooterMeta') || '', fmts: ['pdf', 'docx'], fields: [
      { k: 'header.text', label: _t('export.headerText'), type: 'text', full: true },
      { k: 'page.differentOddEven', label: _t('export.differentOddEven'), type:'checkbox', engines:['typst'], default:false },
      { k: 'header.evenText', label: _t('export.evenHeaderText'), type:'text', full:true, engines:['typst'], default:'' },
      { k: 'header.align', label: _t('export.align'), type: 'select', opts: EXPORT_ALIGNS.slice(0, 3).map(a=>[a,_t({left:'export.alignLeft',center:'export.alignCenter',right:'export.alignRight'}[a])]) },
      { k: 'header.size', label: _t('export.headerSize'), type:'number', min:6, max:24, step:.5, engines:['typst'], default:9 },
      { k: 'header.distance', label: _t('export.headerDistance'), type:'number', min:0, max:50, engines:['typst'], default:10 },
      { k: 'images.widthPct', label: _t('export.imageWidth'), type: 'number', min: 10, max: 100 },
      { k: 'images.maxHeightPct', label: _t('export.imageHeight'), type: 'number', min: 10, max: 100 },
      { k: 'footer.pageNumbers', label: _t('export.showPageNumbers') || '', type: 'checkbox' },
      { k: 'footer.text', label: _t('export.footerTextLabel') || '', type: 'text', full: true },
      { k: 'footer.evenText', label: _t('export.evenFooterText'), type:'text', full:true, engines:['typst'], default:'' },
      { k: 'footer.align', label: _t('export.footerAlign'), type:'select', opts:EXPORT_ALIGNS.slice(0,3).map(a=>[a,_t({left:'export.alignLeft',center:'export.alignCenter',right:'export.alignRight'}[a])]), engines:['typst'], default:'center' },
      { k: 'footer.size', label: _t('export.footerSize'), type:'number', min:6, max:24, step:.5, engines:['typst'], default:9 },
      { k: 'footer.distance', label: _t('export.footerDistance'), type:'number', min:0, max:50, engines:['typst'], default:10 },
      { k: 'footer.numberFormat', label: _t('export.pageNumberFormat'), type:'select', opts:[['decimal','1, 2, 3'],['lowerRoman','i, ii, iii'],['upperRoman','I, II, III'],['lowerLetter','a, b, c'],['upperLetter','A, B, C']], engines:['typst'], default:'decimal' },
      { k: 'footer.start', label: _t('export.pageNumberStart'), type:'number', min:1, max:9999, engines:['typst'], default:1 },
      { k: 'footer.showTotal', label: _t('export.pageNumberTotal'), type:'checkbox', engines:['typst'], default:false },
      { k: 'page.differentFirstPage', label: _t('export.firstPageRunning'), type:'checkbox', engines:['typst'], default:!!state.export.options?.cover?.enabled },
    ]},
    { title: _t('pm.metadata'), fmts: ['pdf', 'docx', 'html', 'epub', 'tex'], publicationMetadata: true },
    { title: _t('export.secMath') || '', fmts: ['pdf', 'docx'], fields: [
      { k: 'math.dpi', label: _t('export.mathDpi') || '', type: 'number', min: 100, max: 500, step: 10 },
    ]},
    { title: _t('export.secHtmlTheme') || '', fmts: ['html'], fields: [
      { k: 'htmlTheme', label: _t('export.htmlThemeLabel') || '', type: 'select', opts: [['light', _t('export.themeLight') || ''], ['dark', _t('export.themeDark') || ''], ['sepia', _t('export.themeSepia') || '']] },
    ]},
    { title: _t('export.pdfEngine'), engine:true, fmts: ['pdf'], fields: [
      { k:'pdf.engine',label:_t('export.pdfEngine'),type:'select',opts:[['rust',_t('export.pdfEngineNative')],['typst','Typst'],['xelatex','XeLaTeX'],['pdflatex','pdfLaTeX']],full:true },
      { k:'pdf.engineHint',label:_t('export.pdfEngineHint'),type:'note',full:true },
    ]},
    { title: _t('export.secFigures'), fmts: ['pdf','docx','html','epub'], fields: [
      { k:'figures.style',label:_t('export.figureStyle'),type:'select',opts:[['original',_t('export.figureOriginal')],['research',_t('export.figureResearch')]] },
      { k:'figures.widthMm',label:_t('export.figureWidth'),type:'number',min:45,max:300 },
      { k:'figures.fontSizePt',label:_t('export.figureFontSize'),type:'number',min:5,max:18,step:.5 },
    ]},
    { title: _t('export.secSlides') || '', fmts: ['pptx'], fields: [
      { k: 'theme', label: _t('export.slidesTheme') || '', type: 'select', opts: ['black', 'white', 'league', 'beige', 'night', 'serif', 'simple', 'solarized', 'blood', 'moon', 'sky'] },
      { k: 'transition', label: _t('export.slidesTransition') || '', type: 'select', opts: ['slide', 'fade', 'zoom', 'none'] },
      { k: 'pptxTitleFade', label: [_t('editor.headingWord'), _t('presentation.transitionFade')].join(' · '), type: 'checkbox', default: false },
      { k: 'slidesHint', label: _t('export.slidesHint') || '', type: 'note', full: true },
    ]},
  ];
  if (state.export.fmt === 'pptx') {
    const slides = sections.find(section => section.fmts?.includes('pptx'));
    const native = state.export.options?.pptxLayout?.startsWith('pptx-');
    return [native ? { ...slides, fields: slides.fields.filter(field => field.k === 'slidesHint') } : slides, {
      ...tableOptions, fmts: ['pptx'],
      fields: tableOptions.fields.filter(field => !['table.cellPadding', 'table.cellSize'].includes(field.k)),
    }];
  }
  const texPdf = state.export.fmt === 'pdf' && ['xelatex','pdflatex'].includes(state.export.options?.pdf?.engine);
  if (!texPdf) return sections;
  // Show only controls actually supported by the selected output engine.
  return [sections.find(s=>s.engine),...sections.filter(s=>s.fmts?.includes('tex')).map(s=>({...s,fmts:['pdf'],fields:s.fields.filter(f=>f.k!=='tex.bibEngine')})),
    ...sections.filter(s=>s.publicationMetadata).map(s=>({...s,fmts:['pdf']}))];
}


function expGet(obj, path) {
  return path.split('.').reduce((o, k) => (o == null || !Object.hasOwn(o,k) ? undefined : o[k]), obj);
}
function expSet(obj, path, val) {
  const ks = path.split('.');
  // This setter also receives AI-proposed dotted paths. Fixed UI options have
  // no prototype segments; never walk inherited objects from such a path.
  if(ks.some(k=>['__proto__','prototype','constructor'].includes(k)))return false;
  let o = obj;
  for (let i = 0; i < ks.length - 1; i++) {
    if (!Object.hasOwn(o,ks[i]) || typeof o[ks[i]] !== 'object' || o[ks[i]] === null) o[ks[i]] = {};
    o = o[ks[i]];
  }
  o[ks[ks.length - 1]] = val;
  return true;
}
const EXPORT_EPUB_NUMERIC = {
  'epub.fontSize': { min: 6, max: 72, inherit: 'typography.size', fallback: 11, unit: 'pt' },
  'epub.lineHeight': { min: 1, max: 5, inherit: 'typography.lineHeight', fallback: 1.6, unit: '' },
  'epub.marginV': { min: 0, max: 40, fallback: 5, unit: '%' },
  'epub.marginH': { min: 0, max: 40, fallback: 8, unit: '%' }
};
function expEpubNumericValid(value, rule) {
  return typeof value === 'number' && Number.isFinite(value) && value >= rule.min && value <= rule.max;
}
function expEpubNumericIssue(options) {
  if (options.epub != null && (typeof options.epub !== 'object' || Array.isArray(options.epub))) return 'error.epub_invalid_options';
  return Object.entries(EXPORT_EPUB_NUMERIC).some(([key, rule]) => {
    const value = expGet(options, key); return value != null && !expEpubNumericValid(value, rule);
  }) ? 'error.epub_invalid_options' : '';
}
function validateEpubNumericControls(report = false) {
  if (state.export.fmt !== 'epub') return true;
  let first;
  document.querySelectorAll('#export-opts [data-k]').forEach(el => {
    const rule = EXPORT_EPUB_NUMERIC[el.dataset.k]; if (!rule) return;
    const raw = el.dataset.epubNumericInvalid;
    const valid = raw === undefined && !el.validity?.badInput && (el.value.trim() === '' || expEpubNumericValid(Number(el.value), rule));
    el.setCustomValidity?.(valid ? '' : i18n.t('error.epub_invalid_options'));
    el.setAttribute('aria-invalid', String(!valid));
    if (!valid && !first) first = el;
  });
  if (first && report) {
    first.closest?.('.exp-sec')?.classList.add('open');
    for (let node = first.parentElement; node; node = node.parentElement) if (node.tagName === 'DETAILS') node.open = true;
    first.focus?.(); first.reportValidity?.(); showToast(i18n.t('error.epub_invalid_options'));
  }
  return !first;
}
function expDeepMerge(base, over) {
  const out = JSON.parse(JSON.stringify(base || {}));
  if (!over || typeof over !== 'object') return out;
  Object.keys(over).forEach(k => {
    const v = over[k];
    if (v && typeof v === 'object' && !Array.isArray(v) && Object.hasOwn(out,k) && out[k] && typeof out[k] === 'object') {
      Object.defineProperty(out,k,{value:expDeepMerge(out[k],v),enumerable:true,writable:true,configurable:true});
    } else if (v !== undefined) Object.defineProperty(out,k,{value:JSON.parse(JSON.stringify(v)),enumerable:true,writable:true,configurable:true});
  });
  const merged=window.ReadMDPublication?.lineSpacing.inheritGlobal(base,over,out)||out;
  const physical=window.ReadMDPublication?.tracking.inheritGlobal(base,over,merged)||merged;
  return window.ReadMDPublication?.baseline.inheritGlobal(base,over,physical)||physical;
}

async function loadExportPresets() {
  if (state.export.defaults) return true;
  if (!bindPy() && window.READMD_ENGINE !== 'rust') return false;
  try {
    const d = (hasPy && py && typeof py.get_export_presets === 'function')
      ? await py.get_export_presets()
      : await apiFetch('/api/export/presets').then(r => {
        if (!r.ok) throw new Error('HTTP ' + r.status);
        return r.json();
      });
    if (!d || d.ok === false || !d.defaults || !Object.keys(d.defaults).length) return false;
    state.export.defaults = d.defaults || {};
    state.export.htmlDarkPalette = d.htmlDarkPalette || [];
    state.export.presets = d.presets || {};
    state.export.catalog = d.catalog || [];
    state.export.custom = d.custom || {};
    state.export.last = d.last || null;
    if (state.export.last && state.export.last.fmt) state.export.fmt = state.export.last.fmt === 'presentation' ? 'pptx' : state.export.last.fmt;
    if (state.export.last && state.export.last.options) {
      state.export.options = expDeepMerge(state.export.defaults, state.export.last.options);
    } else {
      state.export.options = expDeepMerge(state.export.defaults, {});
    }
    return true;
  } catch (e) {
    console.error(e);
    return false;
  }
}

let exportOpenEpoch = 0;
let exportProfileContext = null;
async function prepareExportProfile(epoch) {
  exportProfileContext = null;
  if (!window.ReadMDPublicationProfile || window.READMD_ENGINE !== 'rust') return true;
  const content = currentExportContent();
  const tab=typeof getActiveTab==='function'?getActiveTab():null,id=state.activeTabId,file=state.file,name=state.sourceName;
  const same=()=>state.activeTabId===id&&state.file===file&&state.sourceName===name&&(typeof getActiveTab!=='function'||getActiveTab()===tab);
  try {
    const response = await apiFetch('/api/publication/profile', {method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({content})});
    const data = await response.json();
    if (epoch !== exportOpenEpoch || !same() || currentExportContent() !== content) return false;
    if (!response.ok || data.ok === false || data.diagnostics?.length) throw Error(data.error_code || data.diagnostics?.[0]?.code || 'publication_metadata_type');
    exportProfileContext = {content,isCurrent:same,session:window.ReadMDPublicationProfile.create(data.options,state.export.options)};
    return true;
  } catch (error) {
    if (epoch === exportOpenEpoch) showToast(i18n.t('error.' + (error.message || 'publication_metadata_type')));
    return false;
  }
}
// A modal's controls share one snapshot. Do not serialize a million-word CM
// document separately for every field; verify at request/preview boundaries.
function exportProfileSession() {return exportProfileContext?.session || null;}
function exportProfileIsCurrent(content) {return !exportProfileContext || exportProfileContext.isCurrent() && exportProfileContext.content===content;}
function effectiveExportOptions(options) {return exportProfileSession()?.request(options) || options;}
async function openExportModal() {
  const epoch = ++exportOpenEpoch;
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  if (state.mode === 'welcome' || state.mode === 'unavailable' || state.mode === 'office-preview') {
    showToast(_t('toast.openDocumentToUse') || '');
    return;
  }
  if (!bindPy() && window.READMD_ENGINE !== 'rust') { showToast(_t('toast.exportBrowserNotice') || ''); return; }
  if (!state.export.ready) {
    const ok = await loadExportPresets();
    if (ok) state.export.ready = true;
    if (epoch !== exportOpenEpoch || state.mode === 'welcome') return;
    if (ok) {if(await prepareExportProfile(epoch))renderExportModal();}
    else showToast(_t('toast.exportModuleLoadFail') || '');
    return;
  }
  if(await prepareExportProfile(epoch))renderExportModal();
}

function closeExportModal() { exportOpenEpoch++; exportProfileContext=null; exportNumberingControl?.destroy(); exportNumberingControl=null; $('export-modal').classList.add('hidden'); cancelNativeExportPreview(); void discardPreparedExports(); }

function mountExportNumbering(host) {
  if(!window.ReadMDPublicationNumbering)return null;
  const source=currentExportContent(),tab=state.activeTabId,file=state.file,name=state.sourceName,documentTab=typeof getActiveTab==='function'?getActiveTab():null;
  const same=()=>state.activeTabId===tab&&state.file===file&&state.sourceName===name&&(typeof getActiveTab!=='function'||getActiveTab()===documentTab)&&host.isConnected!==false;
  const view=()=>typeof cmView==='undefined'?null:cmView;
  return window.ReadMDPublicationNumbering.mount(host,{source,getSource:currentExportContent,isCurrent:same,
    ensureEditor:async()=>{
      if(!same()||currentExportContent()!==source)return null;
      if(!state.editing&&typeof toggleEdit==='function')await toggleEdit();
      const editor=view();if(!same()||!state.editing||!editor)return null;
      return {view:editor,source:currentExportContent(),current:()=>same()&&state.editing&&view()===editor};
    },
    onApplied:()=>{closeExportModal();view()?.focus();}});
}

function currentExportContent() {
  if (state.editing) {
    if (typeof getEditContent === 'function') {
      const txt = getEditContent();
      if (typeof txt === 'string') return txt;
    }
    return $('edit-area')?.value ?? '';
  }
  if (state.mode === 'file') return state.original ?? state.fixed ?? '';
  return state.fixed ?? state.original ?? '';
}
function currentExportName() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  let n = '';
  if (state.mode === 'file' && state.file) n = state.file.split(/[\\/]/).pop();
  else n = (state.sourceName || (_t('export.defaultExportName') || '')).split(/[\\/]/).pop();
  n = n.replace(/\.[^.]+$/, '');
  return n || (_t('export.defaultExportName') || '');
}


function renderExportModal() {
  if (state.export.fmt === 'presentation') state.export.fmt = 'pptx';
  $('export-modal').classList.remove('hidden');
  document.querySelectorAll('#export-box .exp-fmt').forEach(button => {
    const selected = button.dataset.fmt === state.export.fmt;
    button.classList.toggle('active', selected);
    button.setAttribute('aria-selected', String(selected));
    if (selected) $('export-opts').setAttribute('aria-labelledby', button.id);
  });
  renderExportPresetSelect();
  renderExportSections();
  initExportAiDesigner();
  updateExportLivePreview();
  const r = $('export-result');
  r.textContent = ''; r.className = 'export-result'; r.title = '';
  if ($('export-warns')) $('export-warns').classList.add('hidden');
  $('export-open').classList.add('hidden');
  $('export-reveal').classList.add('hidden');
}

function scientificTablePreviewCss(opts) {
  if (opts.table?.style !== 'three-line') return '';
  const width=Math.max(.25,Math.min(3,Number(opts.table.borderWidth)||.75));
  const border=/^#[0-9a-f]{6}$/i.test(opts.table.borderColor||'')?opts.table.borderColor:'#111111';
  const color=/^#[0-9a-f]{6}$/i.test(opts.typography?.color||'')?opts.typography.color:'#111111';
  return ['#export-preview-mini-content','#export-preview-full-page','.export-page-body'].map(root=>`
    ${root} table { border-collapse:collapse!important;border:${width*2}pt solid ${border}!important;border-left:0!important;border-right:0!important; }
    ${root} th,${root} td { border:0!important;background:transparent!important;color:${color}!important; }
    ${root} thead th { border-bottom:${width}pt solid ${border}!important; }
    ${root} tbody tr:nth-child(even),${root} tbody tr:nth-child(even) td { background:transparent!important; }
  `).join('\n');
}
function generateExportPreviewCss(opts, fmt) {
  opts = opts || {};
  if (fmt === 'html' && opts.htmlTheme === 'dark') {
    opts = expDeepMerge(opts, {});
    for (const [key, original, dark] of state.export.htmlDarkPalette || []) {
      const value = expGet(opts, key);
      if (typeof value !== 'string' || value.trim().toLowerCase() === original) expSet(opts, key, dark);
    }
  }
  const ty = opts.typography || {};
  const hd = opts.headings || {};
  const tb = opts.table || {};
  const code = opts.code || {};
  const quote = opts.quote || {};
  const link = opts.link || {};
  const hr = opts.hr || {};
  const page = opts.page || {};
  const htmlTheme = opts.htmlTheme || 'light';

  const fontMap = {
    'MicrosoftYaHei': '"Microsoft YaHei", "Microsoft YaHei UI", "PingFang SC", "微软雅黑", sans-serif',
    'SimHei': '"SimHei", "黑体", sans-serif',
    'SimSun': '"SimSun", "宋体", serif',
    'KaiTi': '"KaiTi", "楷体", serif',
    'DengXian': '"DengXian", "等线", sans-serif',
    'Arial': 'Arial, sans-serif',
  };
  const fontFamily = fontMap[ty.font] || fontMap['MicrosoftYaHei'];

  let pageBg = '#ffffff';
  let baseFg = ty.color || '#262626';
  let codeBg = code.bg || '#f5f6f8';
  let quoteBg = quote.bg || '#f3f6ff';

  if (fmt === 'html') {
    baseFg = '#262626';
    if (htmlTheme === 'dark') {
      pageBg = '#14161a';
      baseFg = '#d6d9de';
    } else if (htmlTheme === 'sepia') {
      pageBg = '#faf4e7';
      baseFg = '#3b2f1d';
    }
  }

  const h1 = hd.h1 || { size: 20, color: '#1a1a1a', bold: true, align: 'left', before: 18, after: 10 };
  const h2 = hd.h2 || { size: 16, color: '#1f2937', bold: true, align: 'left', before: 14, after: 8 };
  const h3 = hd.h3 || { size: 14, color: '#2d3748', bold: true, align: 'left', before: 12, after: 6 };
  const h4 = hd.h4 || { size: 12, color: '#374151', bold: true, align: 'left', before: 10, after: 6 };
  const h5 = hd.h5 || { size: 11, color: '#4a5568', bold: true, align: 'left', before: 8, after: 4 };
  const h6 = hd.h6 || { size: 10.5, color: '#4a5568', bold: true, align: 'left', before: 8, after: 4 };

  return `
    /* Mini Preview Dynamic Styling */
    #export-preview-mini-page {
      background: ${pageBg} !important;
      color: ${baseFg} !important;
      font-family: ${fontFamily} !important;
      text-align: ${ty.align || 'left'} !important;
    }
    #export-preview-mini-content {
      color: ${baseFg} !important;
      font-family: ${fontFamily} !important;
      font-size: 3.5px !important;
      line-height: ${ty.lineHeight ?? 1.6} !important;
    }
    #export-preview-mini-content p, #export-preview-mini-content li, #export-preview-mini-content span, #export-preview-mini-content div {
      color: ${baseFg} !important;
      font-size: ${(ty.size ?? 11) * 0.32}px !important;
      line-height: ${ty.lineHeight ?? 1.6} !important;
      text-align: ${ty.align || 'left'} !important;
    }
    #export-preview-mini-content p {
      margin: ${(ty.spacing ?? 6) * 0.25}px 0 !important;
    }
    #export-preview-mini-content h1 {
      color: ${h1.color || '#1a1a1a'} !important;
      font-size: ${(h1.size ?? 20) * 0.35}px !important;
      font-weight: ${h1.bold ? 'bold' : 'normal'} !important;
      text-align: ${h1.align || 'left'} !important;
      margin-top: ${(h1.before ?? 18) * 0.2}px !important;
      margin-bottom: ${(h1.after ?? 10) * 0.2}px !important;
      border-bottom: none !important;
    }
    #export-preview-mini-content h2 {
      color: ${h2.color || '#1f2937'} !important;
      font-size: ${(h2.size ?? 16) * 0.35}px !important;
      font-weight: ${h2.bold ? 'bold' : 'normal'} !important;
      text-align: ${h2.align || 'left'} !important;
      margin-top: ${(h2.before ?? 14) * 0.2}px !important;
      margin-bottom: ${(h2.after ?? 8) * 0.2}px !important;
      border-bottom: none !important;
    }
    #export-preview-mini-content h3 {
      color: ${h3.color || '#2d3748'} !important;
      font-size: ${(h3.size ?? 14) * 0.35}px !important;
      font-weight: ${h3.bold ? 'bold' : 'normal'} !important;
      text-align: ${h3.align || 'left'} !important;
      margin-top: ${(h3.before ?? 12) * 0.2}px !important;
      margin-bottom: ${(h3.after ?? 6) * 0.2}px !important;
    }
    #export-preview-mini-content h4, #export-preview-mini-content h5, #export-preview-mini-content h6 {
      color: ${h4.color || '#374151'} !important;
      font-size: ${(h4.size ?? 12) * 0.35}px !important;
      font-weight: ${h4.bold ? 'bold' : 'normal'} !important;
      text-align: ${h4.align || 'left'} !important;
    }
    #export-preview-mini-content table {
      border-collapse: collapse !important;
      width: ${tb.widthPct ?? 100}% !important;
      margin: 3px auto !important;
      font-size: ${(tb.cellSize ?? 10) * 0.32}px !important;
    }
    #export-preview-mini-content th, #export-preview-mini-content td {
      border: 0.5px solid ${tb.borderColor || '#c8cdd4'} !important;
      padding: 1px 2px !important;
      text-align: ${tb.align || 'left'} !important;
      color: ${baseFg} !important;
    }
    #export-preview-mini-content th {
      background: ${tb.headerBg || '#3b6ef5'} !important;
      color: ${tb.headerColor || '#ffffff'} !important;
      font-weight: ${tb.headerBold ? 'bold' : 'normal'} !important;
    }
    #export-preview-mini-content tbody tr:nth-child(even) td {
      background: ${tb.banded ? (tb.bandColor || '#f3f5f9') : 'transparent'} !important;
    }
    #export-preview-mini-content pre {
      background: ${codeBg} !important;
      color: ${code.color || '#2f3b4a'} !important;
      border: 0.5px solid ${code.borderColor || '#dfe3e8'} !important;
      border-radius: ${code.rounded ? '2px' : '0'} !important;
      padding: 2px 3px !important;
      font-size: ${(code.size ?? 9.5) * 0.32}px !important;
      margin: 2px 0 !important;
    }
    #export-preview-mini-content code {
      font-family: ${code.font || 'Consolas'}, Consolas, monospace !important;
    }
    #export-preview-mini-content :not(pre) > code {
      background: ${codeBg} !important;
      color: ${fmt === 'html' && htmlTheme === 'dark' ? '#ff99b0' : '#c7254e'} !important;
      padding: 0 1px !important;
    }
    #export-preview-mini-content blockquote {
      margin: 2px 0 !important;
      padding: 1px 4px !important;
      background: ${quoteBg} !important;
      color: ${quote.color || '#4a5568'} !important;
      border-left: 2px solid ${quote.barColor || '#3b6ef5'} !important;
    }
    #export-preview-mini-content blockquote p {
      color: ${quote.color || '#4a5568'} !important;
    }
    #export-preview-mini-content a {
      color: ${link.color || '#2b6cb0'} !important;
    }
    #export-preview-mini-content hr {
      border: none !important;
      border-top: 0.5px solid ${hr.color || '#d8dce2'} !important;
      margin: 3px 0 !important;
    }

    /* Full Modal Preview Dynamic Styling */
    #export-preview-full-page {
      width: 100% !important;
      height: auto !important;
      min-height: 100% !important;
      overflow: visible !important;
      display: flex !important;
      flex-direction: column !important;
      align-items: center !important;
      gap: 24px !important;
      background: transparent !important;
      box-shadow: none !important;
      padding: 0 !important;
    }
    .export-preview-page-sheet {
      background: ${pageBg} !important;
      color: ${baseFg} !important;
      font-family: ${fontFamily} !important;
      font-size: ${ty.size ?? 11}pt !important;
      line-height: ${ty.lineHeight ?? 1.6} !important;
      text-align: ${ty.align || 'left'} !important;
      padding: ${page.marginTop ?? 20}mm ${page.marginRight ?? 18}mm ${page.marginBottom ?? 20}mm ${page.marginLeft ?? 18}mm !important;
      width: ${exportPaperSize(page)[0]}mm; height: ${exportPaperSize(page)[1]}mm;
      box-sizing: border-box !important;
      overflow: hidden !important;
      display: flex !important;
      flex-direction: column !important;
      justify-content: space-between !important;
      box-shadow: 0 4px 24px rgba(0, 0, 0, 0.35) !important;
      border-radius: 2px !important;
      margin-bottom: 24px !important;
      flex-shrink: 0 !important;
    }
    .export-page-body {
      flex: 1 1 auto !important;
      min-height: 0 !important;
      overflow: hidden !important;
      word-break: break-word !important;
    }
    #export-preview-full-page p, .export-preview-page-sheet p, .export-page-body p, #export-preview-full-page li, .export-page-body li, #export-preview-full-page span, .export-page-body span, #export-preview-full-page div, .export-page-body div {
      color: ${baseFg} !important;
      font-size: ${ty.size ?? 11}pt !important;
      line-height: ${ty.lineHeight ?? 1.6} !important;
      text-align: ${ty.align || 'left'} !important;
    }
    #export-preview-full-page p, .export-page-body p {
      margin: ${ty.spacing ?? 6}pt 0 !important;
      text-indent: ${ty.firstLineIndent ?? 0}mm;
    }
    #export-preview-full-page h1, .export-page-body h1 {
      color: ${h1.color || '#1a1a1a'} !important;
      font-size: ${h1.size ?? 20}pt !important;
      font-weight: ${h1.bold ? 'bold' : 'normal'} !important;
      text-align: ${h1.align || 'left'} !important;
      margin-top: ${h1.before ?? 18}pt !important;
      margin-bottom: ${h1.after ?? 10}pt !important;
      line-height: 1.35 !important;
      border-bottom: none !important;
    }
    #export-preview-full-page h2, .export-page-body h2 {
      color: ${h2.color || '#1f2937'} !important;
      font-size: ${h2.size ?? 16}pt !important;
      font-weight: ${h2.bold ? 'bold' : 'normal'} !important;
      text-align: ${h2.align || 'left'} !important;
      margin-top: ${h2.before ?? 14}pt !important;
      margin-bottom: ${h2.after ?? 8}pt !important;
      line-height: 1.35 !important;
      border-bottom: none !important;
    }
    #export-preview-full-page h3, .export-page-body h3 {
      color: ${h3.color || '#2d3748'} !important;
      font-size: ${h3.size ?? 14}pt !important;
      font-weight: ${h3.bold ? 'bold' : 'normal'} !important;
      text-align: ${h3.align || 'left'} !important;
      margin-top: ${h3.before ?? 12}pt !important;
      margin-bottom: ${h3.after ?? 6}pt !important;
      line-height: 1.35 !important;
    }
    #export-preview-full-page h4, .export-page-body h4 {
      color: ${h4.color || '#374151'} !important;
      font-size: ${h4.size ?? 12}pt !important;
      font-weight: ${h4.bold ? 'bold' : 'normal'} !important;
      text-align: ${h4.align || 'left'} !important;
      margin-top: ${h4.before ?? 10}pt !important;
      margin-bottom: ${h4.after ?? 6}pt !important;
    }
    #export-preview-full-page h5, .export-page-body h5 {
      color: ${h5.color || '#4a5568'} !important;
      font-size: ${h5.size ?? 11}pt !important;
      font-weight: ${h5.bold ? 'bold' : 'normal'} !important;
      text-align: ${h5.align || 'left'} !important;
      margin-top: ${h5.before ?? 8}pt !important;
      margin-bottom: ${h5.after ?? 4}pt !important;
    }
    #export-preview-full-page h6, .export-page-body h6 {
      color: ${h6.color || '#4a5568'} !important;
      font-size: ${h6.size ?? 10.5}pt !important;
      font-weight: ${h6.bold ? 'bold' : 'normal'} !important;
      text-align: ${h6.align || 'left'} !important;
      margin-top: ${h6.before ?? 8}pt !important;
      margin-bottom: ${h6.after ?? 4}pt !important;
    }
    #export-preview-full-page table, .export-page-body table {
      border-collapse: collapse !important;
      width: ${tb.widthPct ?? 100}% !important;
      margin: 12pt auto !important;
      font-size: ${tb.cellSize ?? 10}pt !important;
    }
    #export-preview-full-page th, .export-page-body th, #export-preview-full-page td, .export-page-body td {
      border: ${tb.borderWidth ?? 0.75}px solid ${tb.borderColor || '#c8cdd4'} !important;
      padding: ${tb.cellPadding ?? 6}px !important;
      text-align: ${tb.align || 'left'} !important;
      color: ${baseFg} !important;
    }
    #export-preview-full-page th, .export-page-body th {
      background: ${tb.headerBg || '#3b6ef5'} !important;
      color: ${tb.headerColor || '#ffffff'} !important;
      font-weight: ${tb.headerBold ? 'bold' : 'normal'} !important;
    }
    #export-preview-full-page tbody tr:nth-child(even) td, .export-page-body tbody tr:nth-child(even) td {
      background: ${tb.banded ? (tb.bandColor || '#f3f5f9') : 'transparent'} !important;
    }
    #export-preview-full-page pre, .export-page-body pre {
      background: ${codeBg} !important;
      color: ${code.color || '#2f3b4a'} !important;
      border: ${code.borderWidth ?? 0.5}px solid ${code.borderColor || '#dfe3e8'} !important;
      border-radius: ${code.rounded ? '6px' : '0'} !important;
      padding: 10pt 12pt !important;
      overflow: auto !important;
      font-family: ${code.font || 'Consolas'}, Consolas, monospace !important;
      font-size: ${code.size ?? 9.5}pt !important;
      line-height: 1.5 !important;
      margin: 8pt 0 !important;
    }
    #export-preview-full-page code, .export-page-body code {
      font-family: ${code.font || 'Consolas'}, Consolas, monospace !important;
    }
    #export-preview-full-page :not(pre) > code, .export-page-body :not(pre) > code {
      background: ${codeBg} !important;
      color: ${fmt === 'html' && htmlTheme === 'dark' ? '#ff99b0' : '#c7254e'} !important;
      padding: 2px 5px !important;
      border-radius: 4px !important;
      font-size: 0.92em !important;
    }
    #export-preview-full-page blockquote, .export-page-body blockquote {
      margin: 8pt 0 !important;
      padding: 8pt 14pt !important;
      background: ${quoteBg} !important;
      color: ${quote.color || '#4a5568'} !important;
      border-left: 4px solid ${quote.barColor || '#3b6ef5'} !important;
    }
    #export-preview-full-page blockquote p, .export-page-body blockquote p {
      color: ${quote.color || '#4a5568'} !important;
      margin: 4pt 0 !important;
    }
    #export-preview-full-page a, .export-page-body a {
      color: ${link.color || '#2b6cb0'} !important;
      text-decoration: underline !important;
    }
    #export-preview-full-page hr, .export-page-body hr {
      border: none !important;
      border-top: 1px solid ${hr.color || '#d8dce2'} !important;
      margin: 14pt 0 !important;
    }
    #export-preview-full-page img, .export-page-body img {
      max-width: 100% !important;
      height: auto !important;
    }
    .export-page-header, .export-page-footer {
      color: ${baseFg} !important;
      opacity: 0.65;
      border-color: ${baseFg}33 !important;
    }
  ` + (fmt === 'html' ? `
    #export-preview-full-page .export-preview-html-sheet {
      width: min(852px, 100%) !important; max-width: none; height: auto;
      min-height: 0 !important; padding: 24px 16px 64px !important;
    }
    #export-preview-full-page .export-preview-html-sheet p {
      margin-top: 1em !important; margin-bottom: ${ty.spacing ?? 6}pt !important;
    }
    #export-preview-full-page .export-preview-html-sheet table { margin: 8px auto !important; }
    #export-preview-full-page .export-preview-html-sheet blockquote {
      margin: 8px 0 !important; padding: 8px 14px !important;
    }
    #export-preview-full-page .export-preview-html-sheet blockquote p { margin: 4px 0 !important; }
    #export-preview-full-page .export-preview-html-sheet hr { margin: 16px 0 !important; }
  ` : '') + scientificTablePreviewCss(opts);
}

/**
 * 真实渲染 DOM 像素高度测量与智能切分引擎
 * 按选定纸张和边距估算分页；PDF / Word 使用各自的原生排版引擎。
 */
function paginateHtmlIntoExportSheets(fullHtml, opts = {}) {
  const page = opts.page || {};
  const [PAGE_WIDTH_MM, PAGE_HEIGHT_MM] = exportPaperSize(page);
  const marginTop = Number(page.marginTop ?? 20);
  const marginBottom = Number(page.marginBottom ?? 20);
  const marginLeft = Number(page.marginLeft ?? 18);
  const marginRight = Number(page.marginRight ?? 18);

  // 转换为 px (1mm = 3.7795px at 96 DPI)
  const MM_TO_PX = 3.779527559;
  const contentWidthPx = Math.max(200, (PAGE_WIDTH_MM - marginLeft - marginRight) * MM_TO_PX);
  // 可用正文高度（扣除上下边距和页眉页脚预留）
  const usableBodyHeightPx = Math.max(200, (PAGE_HEIGHT_MM - marginTop - marginBottom - 18) * MM_TO_PX);

  // 1. 创建离屏度量容器
  const measureHost = document.createElement('div');
  measureHost.id = 'export-preview-measure-host';
  measureHost.style.cssText = `
    position: absolute !important;
    left: -9999px !important;
    top: 0 !important;
    visibility: hidden !important;
    width: ${contentWidthPx}px !important;
    box-sizing: border-box !important;
    pointer-events: none !important;
    word-break: break-word !important;
  `;
  measureHost.className = 'export-page-body';
  measureHost.innerHTML = fullHtml;
  document.body.appendChild(measureHost);
  renderMath(measureHost);

  const pages = [];
  let currentPageElements = [];
  let currentHeight = 0;

  function pushCurrentPage() {
    if (currentPageElements.length > 0) {
      const container = document.createElement('div');
      currentPageElements.forEach(el => container.appendChild(el));
      pages.push(container.innerHTML);
      currentPageElements = [];
      currentHeight = 0;
    }
  }

  const childNodes = Array.from(measureHost.children);

  if (childNodes.length === 0) {
    document.body.removeChild(measureHost);
    return [fullHtml || ''];
  }

  for (let i = 0; i < childNodes.length; i++) {
    const el = childNodes[i];
    const rect = el.getBoundingClientRect();
    const computed = window.getComputedStyle(el);
    const mTop = parseFloat(computed.marginTop) || 0;
    const mBottom = parseFloat(computed.marginBottom) || 0;
    const blockHeight = (rect.height || el.offsetHeight || 20) + mTop + mBottom;

    // 手动分页符
    if (el.tagName === 'DIV' && el.style.pageBreakAfter === 'always') {
      pushCurrentPage();
      continue;
    }

    // 判断当前页是否放得下
    if (currentHeight + blockHeight <= usableBodyHeightPx) {
      currentPageElements.push(el.cloneNode(true));
      currentHeight += blockHeight;
    } else {
      // 放不下了，如果当前页已有内容，先落页
      if (currentPageElements.length > 0) {
        pushCurrentPage();
      }

      // 如果单个元素高度本身就超过单页（例如超长段落、超长表格或超长代码块）
      if (blockHeight > usableBodyHeightPx) {
        if (el.tagName === 'TABLE') {
          // 表格按行拆分
          const rows = Array.from(el.querySelectorAll('tr'));
          const thead = el.querySelector('thead');
          let tablePart = document.createElement('table');
          tablePart.className = el.className;
          let tbody = document.createElement('tbody');
          tablePart.appendChild(tbody);
          if (thead) tablePart.appendChild(thead.cloneNode(true));

          let subHeight = thead ? 36 : 0;
          rows.forEach(tr => {
            if (tr.parentElement && tr.parentElement.tagName === 'THEAD') return;
            const rH = tr.offsetHeight || 28;
            if (subHeight + rH > usableBodyHeightPx && tbody.children.length > 0) {
              currentPageElements.push(tablePart);
              pushCurrentPage();
              tablePart = document.createElement('table');
              tablePart.className = el.className;
              if (thead) tablePart.appendChild(thead.cloneNode(true));
              tbody = document.createElement('tbody');
              tablePart.appendChild(tbody);
              subHeight = thead ? 36 : 0;
            }
            tbody.appendChild(tr.cloneNode(true));
            subHeight += rH;
          });
          if (tbody.children.length > 0) {
            currentPageElements.push(tablePart);
            currentHeight = subHeight;
          }
        } else if (el.tagName === 'P' || el.tagName === 'BLOCKQUOTE') {
          // 长段落拆分
          const text = el.innerText || el.textContent || '';
          const sentences = text.split(/(?<=[。！？\.\!\?\n])/);
          let pPart = document.createElement(el.tagName.toLowerCase());
          pPart.className = el.className;
          let subText = '';

          sentences.forEach(s => {
            pPart.textContent = subText + s;
            measureHost.appendChild(pPart);
            const pH = pPart.offsetHeight;
            measureHost.removeChild(pPart);

            if (currentHeight + pH > usableBodyHeightPx && subText.length > 0) {
              pPart.textContent = subText;
              currentPageElements.push(pPart.cloneNode(true));
              pushCurrentPage();
              pPart = document.createElement(el.tagName.toLowerCase());
              pPart.className = el.className;
              subText = s;
            } else {
              subText += s;
            }
          });
          if (subText.length > 0) {
            pPart.textContent = subText;
            currentPageElements.push(pPart);
            currentHeight = pPart.offsetHeight || 20;
          }
        } else {
          // 其他不可拆分块（如 code block, img），直接整块放入新页
          currentPageElements.push(el.cloneNode(true));
          currentHeight = blockHeight;
        }
      } else {
        currentPageElements.push(el.cloneNode(true));
        currentHeight = blockHeight;
      }
    }
  }

  pushCurrentPage();
  document.body.removeChild(measureHost);

  return pages.length > 0 ? pages : [fullHtml];
}

let nativeExportPreview = { generation: 0, signature: '', timer: null, controller: null, taskId:'', pageController: null, pagePending: false, data: null, missingCapability: null, page: 1, pageCache: new Map(), blobUrl: '' };

function cancelNativeExportPreview() {
  nativeExportPreview.generation++;
  clearTimeout(nativeExportPreview.timer);
  nativeExportPreview.controller?.abort();
  if (nativeExportPreview.taskId) void window.ReadMDTask.requestCancel(nativeExportPreview.taskId);
  nativeExportPreview.taskId='';
  nativeExportPreview.pageController?.abort();
  nativeExportPreview.pagePending = false;
  nativeExportPreview.pageCache.clear();
  nativeExportPreview.feedback = null;
  previewAction(null);
  if (nativeExportPreview.blobUrl) URL.revokeObjectURL(nativeExportPreview.blobUrl);
  nativeExportPreview.signature = ''; nativeExportPreview.data = null; nativeExportPreview.missingCapability = null; nativeExportPreview.blobUrl = '';
  document.querySelectorAll('.export-slide-frame, .export-epub-frame').forEach(frame => { frame._readmdDispose?.(); frame.remove(); });
  $('export-preview-mini-page')?.classList.remove('is-slide-preview', 'is-source-preview', 'is-html-preview');
  $('export-preview-card')?.classList.remove('is-slide-preview');
  $('export-preview-modal')?.classList.remove('is-slide-preview');
  const miniPage = $('export-preview-mini-page');
  if (miniPage) {
    miniPage.classList.remove('is-native-preview');
    miniPage.style.height = '';
  }
  $('export-preview-card')?.classList.remove('hidden');
  $('export-preview-capability')?.remove();
  document.querySelectorAll('#export-preview-mini-content, #export-preview-modal .export-preview-paper-wrapper').forEach(host => {
    host.classList.remove('export-html-pending'); host.querySelector('.export-html-loading')?.remove(); delete host.dataset.ready;
  });
}

const exportFigureCache=new Map();
async function prepareExportFigures(content,options,signal) {
  if(!/(?:`{3,}|~{3,})\s*(?:vega(?:-lite)?|mermaid|chart(?:js|\.js)?|graphviz|viz|dot|tikz|plantuml|puml|wavedrom|bitfield)\b/i.test(content))return options;
  const figures={...(options.figures||{})};delete figures.rendered;
  const request=await apiFetch('/api/diagram/render',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({action:'fences',content,figures}),signal});
  const parsed=await request.json();if(!parsed.ok)throw new Error(apiMessage(parsed,'reader.diagramRenderFailed'));
  const snapshots=[];let bytes=0;
  for(const item of parsed.fences||[]){
    if(!['vega','vega-lite','mermaid','chart','chartjs','chart.js','graphviz','viz','dot','tikz','plantuml','puml','wavedrom','bitfield'].includes(item.engine))continue;
    if(signal?.aborted)throw new DOMException('Cancelled','AbortError');
    let svg=exportFigureCache.get(item.key);
    if(!svg){
      const holder=document.createElement('div');holder.style.cssText='position:fixed;left:-10000px;top:0;width:960px;pointer-events:none;visibility:hidden';document.body.append(holder);
      let canvas;
      try{
        let rendered;
        if (item.engine === 'plantuml' || item.engine === 'puml') {
          const response = await apiFetch('/api/diagram/render', { method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ action: 'render', engine: item.engine, code: item.code, figures, allow_remote: false }), signal });
          const data = await response.json();
          if (!response.ok || !data.ok || typeof data.svg !== 'string') throw exportSnapshotFailure(data.error_code || 'diagram_render_failed');
          rendered = diagramOutputMarkup(data.svg);
        } else rendered=await renderLocalDiagram(item.engine,item.code,holder,{...figures,export:true});
        if(rendered instanceof Element)holder.replaceChildren(rendered);else holder.innerHTML=rendered;
        canvas=holder.querySelector('canvas');
        if(canvas){
          const chart=canvas._readmdChart;if(chart){chart.options.animation=false;chart.update('none');}
          const width=Math.max(45,Math.min(300,Number(figures.widthMm)||89)),height=width*canvas.height/canvas.width;
          svg=`<svg xmlns="http://www.w3.org/2000/svg" width="${width}mm" height="${height}mm" viewBox="0 0 ${canvas.width} ${canvas.height}" data-readmd-raster="true"><rect width="100%" height="100%" fill="white"/><image width="${canvas.width}" height="${canvas.height}" href="${canvas.toDataURL('image/png')}"/></svg>`;
        }else{
          const element=holder.querySelector('svg');if(!element)throw new Error('diagram_render_failed');
          // Publication output is static. Mermaid ships unused @keyframes in
          // every SVG; retain ordinary style rules, remove animation and
          // resource-loading rules rather than weakening the SVG validator.
          element.querySelectorAll('style').forEach(style=>{
            const sheet=new CSSStyleSheet();sheet.replaceSync(style.textContent);
            const rules=[];for(const rule of sheet.cssRules){if(rule.type!==CSSRule.STYLE_RULE)continue;for(const name of [...rule.style])if(/^(?:animation|transition)(?:-|$)/.test(name))rule.style.removeProperty(name);rules.push(rule.cssText);}style.textContent=rules.join('\n');
          });
          element.setAttribute('xmlns','http://www.w3.org/2000/svg');svg=new XMLSerializer().serializeToString(element);
        }
        if(svg.length>4*1024*1024)throw new Error('diagram_input_too_large');
        while(exportFigureCache.size && (exportFigureCache.size>=16 || [...exportFigureCache.values()].reduce((sum,s)=>sum+s.length,0)+svg.length>16*1024*1024))exportFigureCache.delete(exportFigureCache.keys().next().value);exportFigureCache.set(item.key,svg);
      } finally {(canvas||holder.querySelector('canvas'))?._readmdChart?.destroy();holder.remove();}
    }
    bytes+=svg.length;if(bytes>16*1024*1024||snapshots.length>=128)throw new Error('diagram_input_too_large');
    snapshots.push({key:item.key,svg});
  }
  return {...options,figures:{...figures,rendered:snapshots}};
}
// The mini preview is itself a button. Keep Cancel/Retry beside it so both
// controls stay keyboard accessible, including when the full preview is open.
function previewAction(key, action) {
  for (const id of ['export-preview-action', 'export-preview-full-action']) {
    const button = $(id); if (!button) continue;
    button.hidden = !key; button.onclick = action || null;
    if (key) { button.dataset.i18n = key; button.textContent = _t(key); }
  }
}

function renderPreviewFeedback() {
  const {message, retry, key} = nativeExportPreview.feedback;
  const mini = $('export-preview-mini-content');
  if (mini) { mini.textContent = message; mini.setAttribute('aria-busy', 'false'); }
  const meta = $('export-preview-paper-meta');
  if (meta) meta.textContent = message;
  previewAction(key, retry);
  const wrapper = $('export-preview-modal')?.querySelector('.export-preview-paper-wrapper');
  if (wrapper) {
    wrapper.textContent = message;
    wrapper.setAttribute('aria-busy', 'false');
  }
  for (const id of ['export-preview-prev-btn', 'export-preview-next-btn']) {
    const control = $(id); if (control) control.disabled = true;
  }
}

// Keep the current image even when it alone exceeds the history budget.
function keepPreviewPage(page, result) {
  const cache = nativeExportPreview.pageCache;
  cache.delete(page); cache.set(page, result);
  let bytes = 0;
  const size = value => value.png.length + (value.text?.length || 0);
  for (const value of cache.values()) bytes += size(value);
  while (cache.size > 1 && (cache.size > 8 || bytes > EXPORT_PREVIEW_CACHE_BYTES)) {
    const oldest = cache.keys().next().value;
    bytes -= size(cache.get(oldest)); cache.delete(oldest);
  }
}

function renderNativeExportCapabilityRequired(generation) {
  const missing = nativeExportPreview.missingCapability;
  if (!missing) return;
  const mobilePdfPreview = window.READMD_MOBILE === true && ['pdf', 'docx'].includes(state.export.fmt) && missing.id === 'pdfium';
  const mutable = window.ReadMDCapabilities?.canManagePacks?.() ?? (window.READMD_MOBILE !== true);
  const installUnavailable = window.ReadMDCapabilities?.installUnavailableMessage?.() || _t('error.capability_install_unavailable');
  const messageText = mobilePdfPreview ? _t(state.export.fmt === 'docx' ? 'export.docxPreviewUnavailable' : 'export.pdfPreviewUnavailable') +
    (typeof window.ReadMDNativeSaveDocument === 'function' ? ' ' + _t(state.export.fmt === 'docx' ? 'export.docxSaveWithoutPreview' : 'export.pdfSaveWithoutPreview') : '') : !mutable
      ? (missing.id === 'fonts' ? _t('capability.fontsMissing') + ' ' : '') + installUnavailable : _t('error.' + missing.code);
  const card = $('export-preview-card');
  let status = $('export-preview-capability');
  if (card && !status) {
    status = document.createElement('div'); status.id = 'export-preview-capability';
    status.className = 'export-preview-capability'; status.setAttribute('role', 'group');
    card.insertAdjacentElement('afterend', status);
  }
  card?.classList.add('hidden');
  for (const host of [status, $('export-preview-modal')?.querySelector('.export-preview-paper-wrapper')]) {
    if (!host) continue;
    host.replaceChildren(); host.setAttribute('aria-busy', 'false');
    const message = document.createElement('p'); message.textContent = messageText;
    host.append(message);
    // PDF/DOCX generation does not need the desktop page-image renderer.
    // Keep the system export action available without offering an unsupported pack.
    if (mobilePdfPreview || !mutable) continue;
    const install = document.createElement('button'); install.type = 'button'; install.className = 'tb-btn'; install.textContent = _t('capability.installContinue');
    install.onclick = async event => {
      event.stopPropagation();
      if (await ReadMDCapabilities.ensure(missing.id) && generation === nativeExportPreview.generation) {
        nativeExportPreview.signature = ''; updateExportLivePreview();
      }
    };
    host.append(install);
  }
  const meta = $('export-preview-paper-meta'); if (meta) meta.textContent = messageText;
  for (const id of ['export-preview-prev-btn', 'export-preview-next-btn']) {
    const button = $(id); if (button) { button.disabled = true; button.classList.remove('is-visible'); }
  }
}
function requestNativeExportPreview(fmt, options, content, suggestedName, presetName) {
  const payload = { format: fmt, content, baseDir: state.dir || '', suggestedName, options };
  const originTab = typeof getActiveTab === 'function' ? getActiveTab() : null;
  const review = window.ReadMDReview?.snapshot?.(originTab);
  const sourceSignature = JSON.stringify([
    originTab?.id ?? state.activeTabId,
    originTab?.path || originTab?.reviewPath || state.file,
    review?.document_id, review?.generation, review?.review_revision,
  ]);
  const signature = JSON.stringify(payload);
  if (nativeExportPreview.signature === signature && nativeExportPreview.sourceSignature === sourceSignature) {
    if (nativeExportPreview.data) renderNativeExportPreview(presetName, options);
    else if (nativeExportPreview.feedback) renderPreviewFeedback();
    else if (nativeExportPreview.missingCapability) renderNativeExportCapabilityRequired(nativeExportPreview.generation);
    else if (!$('export-preview-modal')?.classList.contains('hidden')) {
      const wrapper = $('export-preview-modal')?.querySelector('.export-preview-paper-wrapper');
      if (wrapper) window.ReadMDTask.loading(wrapper, 'export.previewGenerating');
    }
    return;
  }
  const debounce = nativeExportPreview.signature && nativeExportPreview.lastFormat === fmt ? 140 : 0;
  cancelNativeExportPreview();
  nativeExportPreview.lastFormat = fmt;
  const generation = nativeExportPreview.generation;
  nativeExportPreview.signature = signature; nativeExportPreview.sourceSignature = sourceSignature;
  nativeExportPreview.page = 1; nativeExportPreview.pageCache.clear();
  const mini = $('export-preview-mini-content');
  if (mini) window.ReadMDTask.loading(mini, 'export.previewGenerating');
  $('export-preview-mini-page')?.classList.add('is-native-preview');
  const meta = $('export-preview-paper-meta');
  if (meta) meta.textContent = `${fmt.toUpperCase()} · ${presetName} · ${_t('export.previewGenerating')}`;
  if (!$('export-preview-modal')?.classList.contains('hidden')) {
    const wrapper = $('export-preview-modal').querySelector('.export-preview-paper-wrapper');
    if (wrapper) window.ReadMDTask.loading(wrapper, 'export.previewGenerating');
  }
  const retry = () => {
    if (nativeExportPreview.sourceSignature !== sourceSignature || nativeExportPreview.signature !== signature) return;
    nativeExportPreview.signature = ''; updateExportLivePreview();
  };
  const stop = () => {
    if (generation !== nativeExportPreview.generation) return;
    cancelNativeExportPreview();
    nativeExportPreview.signature = signature; nativeExportPreview.sourceSignature = sourceSignature;
    nativeExportPreview.feedback = {message: _t('task.cancelled'), key: 'plugin.retry', retry};
    renderPreviewFeedback();
  };
  previewAction('common.cancel', stop);
  nativeExportPreview.timer = setTimeout(async () => {
    const controller = new AbortController(); nativeExportPreview.controller = controller;
    const taskId=crypto.randomUUID();nativeExportPreview.taskId=taskId;
    try {
      let previewPayload, frozenPreview;
      const legacyIdentity = await oversizedUntrackedExport(fmt, originTab, content);
      if (['html', 'presentation', 'pptx'].includes(fmt) && legacyIdentity) throw exportSnapshotFailure('review_budget');
      if (!legacyIdentity && usesExportSnapshot(fmt, originTab)) {
        const frozen = await prepareReviewExport(fmt, options, suggestedName, originTab, true);
        if (!frozen || frozen.stamp.content !== window.ReadMDReview.lf(content)) throw exportSnapshotFailure('review_stale_generation');
        if (generation !== nativeExportPreview.generation) return;
        frozenPreview = frozen;
        if (frozen.previewData && Date.now() - frozen.previewDataAt < 60000) {
          applyNativeExportPreview(frozen.previewData, presetName, options); return;
        }
        await bindSnapshotRuntime(frozen);
        await prepareSnapshotFigures(frozen);
        await bindSnapshotRuntime(frozen);
        previewPayload = { snapshot_id: frozen.snapshot_id, task_id: taskId };
      } else {
        payload.options=await prepareExportFigures(content,options,controller.signal);
        previewPayload = {...payload, ...legacyIdentity, task_id:taskId};
      }
      if(generation!==nativeExportPreview.generation)return;
      const response = await apiFetch('/api/export/preview', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({...previewPayload, delivery:'pages'}), signal: controller.signal });
      const data = await response.json();
      if (generation !== nativeExportPreview.generation) return;
      if (!response.ok || !data.ok) {
        if (data.error_code) throw exportSnapshotFailure(data.error_code);
        throw new Error(apiMessage(data,'export.previewFailed'));
      }
      const previewBytes = frozenPreview ? JSON.stringify(data).length : 0;
      if (frozenPreview && previewBytes <= EXPORT_PREVIEW_CACHE_BYTES) {
        frozenPreview.previewData = data; frozenPreview.previewDataAt = Date.now();
        frozenPreview.previewDataBytes = previewBytes;
      }
      applyNativeExportPreview(data, presetName, options);
    } catch (error) {
      if (generation !== nativeExportPreview.generation || error.name === 'AbortError') return;
      const capability = {publication_fonts_unavailable:'fonts', typst_engine_unavailable:'typst', latex_engine_unavailable:'latex', pdf_engine_unavailable:'pdfium'}[error.code];
      if (capability) {
        previewAction(null); nativeExportPreview.missingCapability = { id: capability, code: error.code }; renderNativeExportCapabilityRequired(generation); return;
      }
      const reason = error.code ? apiMessage({ error_code: error.code }, 'export.previewFailed') : error.message;
      nativeExportPreview.feedback = {message: _t('export.previewFailed') + ' · ' + reason, key: 'plugin.retry', retry};
      renderPreviewFeedback();
    } finally {
      if (nativeExportPreview.taskId === taskId) nativeExportPreview.taskId='';
    }
  }, debounce);
}

function applyNativeExportPreview(data, presetName, options) {
  previewAction(null);
  nativeExportPreview.data = data;
  if (data.pdf && !data.firstPage) {
    const bytes = Uint8Array.from(atob(data.pdf), c => c.charCodeAt(0));
    nativeExportPreview.blobUrl = URL.createObjectURL(new Blob([bytes], { type: 'application/pdf' }));
  }
  renderNativeExportPreview(presetName, options);
}

function renderNativeExportPreview(presetName, options) {
  const data = nativeExportPreview.data;
  if (!data) return;
  renderExportWarns(data.warnings || []);
  if (data.format === 'html' && data.styleSheet) { renderHtmlArticlePreview(data, presetName); return; }
  if (data.format === 'html') { renderBrowserExportPreview('html', data.options || options, data.content, presetName); return; }
  if (data.format === 'pptx') { renderPptxExportPreview(data, presetName); return; }
  if (data.format === 'presentation') { renderPresentationExportPreview(data, presetName); return; }
  if (data.mode === 'source') { renderSourceExportPreview(data, presetName); return; }
  if (data.format === 'epub') { renderEpubExportPreview(data, presetName); return; }
  const mini = $('export-preview-mini-content');
  const miniPage = $('export-preview-mini-page');
  if (miniPage) {
    miniPage.classList.add('is-native-preview');
    const [left, bottom, right, top] = data.dimensions || [];
    const width = right - left, height = top - bottom;
    const miniHeight = width > 0 && height > 0 ? 110 * height / width : 148;
    miniPage.style.height = miniHeight + 'px';
    const viewport = miniPage.parentElement;
    if (viewport) miniPage.style.transform = 'scale(' + Math.max(0, Math.min(2.5,
      (viewport.clientWidth - 32) / 110, (viewport.clientHeight - 32) / miniHeight)) + ')';
  }
  const image = (png, className) => {
    const img = document.createElement('img'); img.className = className;
    img.src = 'data:image/png;base64,' + png; img.alt = _t('export.actualPreview'); return img;
  };
  const accessible = text => { const p = document.createElement('p'); p.className = 'export-preview-accessible'; p.textContent = text || ''; return p; };
  if (mini) {
    mini.replaceChildren(); mini.setAttribute('aria-busy', 'false');
    if (data.firstPage) mini.appendChild(image(data.firstPage, 'export-native-page-image'));
    else if (nativeExportPreview.blobUrl) {
      const frame = document.createElement('iframe'); frame.className = 'export-native-pdf-frame';
      frame.title = _t('export.actualPreview'); frame.tabIndex = -1; frame.style.pointerEvents = 'none';
      frame.src = nativeExportPreview.blobUrl + '#page=1&zoom=page-fit&toolbar=0'; mini.append(frame);
    }
    mini.appendChild(accessible(data.text));
  }
  const pageText = _t('export.previewPagesMeta', { total: data.pages });
  const meta = $('export-preview-paper-meta');
  if (meta) meta.textContent = `${data.format.toUpperCase()} · ${options.page?.size || 'A4'} · ${pageText} · ${presetName}${data.mode === 'shared-layout' ? ' · ' + _t('export.docxLayoutReference') + ' (' + (data.previewEngine === 'typst' ? 'Typst' : _t('export.pdfEngineNative')) + ')' : ''}`;
  let style = $('export-preview-dynamic-style');
  if (!style) { style = document.createElement('style'); style.id = 'export-preview-dynamic-style'; document.head.appendChild(style); }
  style.textContent = '';
  const modal = $('export-preview-modal');
  if (!modal || modal.classList.contains('hidden')) return;
  const wrapper = modal.querySelector('.export-preview-paper-wrapper');
  if (!wrapper) return;
  wrapper.setAttribute('aria-busy', 'false'); wrapper.replaceChildren();
  const host = document.createElement('div'); host.id = 'export-preview-full-page';
  const sheet = document.createElement('div'); sheet.className = 'export-preview-page-sheet export-native-sheet'; sheet.dataset.page = String(nativeExportPreview.page);
  const cached = nativeExportPreview.pageCache.get(nativeExportPreview.page);
  const dims = cached?.dimensions || data.dimensions || [];
  if (dims.length === 4) { sheet.style.width = (dims[2] - dims[0]) * 96 / 72 + 'px'; sheet.style.height = (dims[3] - dims[1]) * 96 / 72 + 'px'; }
  const png = nativeExportPreview.page === 1 ? data.firstPage : cached?.png;
  if (png) sheet.appendChild(image(png, 'export-native-page-image'));
  else {
    const frame = document.createElement('iframe'); frame.className = 'export-native-pdf-frame'; frame.title = _t('export.actualPreview');
    frame.src = nativeExportPreview.blobUrl + '#page=' + nativeExportPreview.page + '&zoom=page-fit'; sheet.appendChild(frame);
  }
  sheet.appendChild(accessible(cached?.text ?? data.text)); host.appendChild(sheet); wrapper.appendChild(host);
  const pagesMeta = $('export-preview-pages-meta');
  if (pagesMeta) pagesMeta.textContent = `${nativeExportPreview.page} / ${data.pages}${data.mode === 'shared-layout' ? ' · ' + _t('export.docxLayoutReference') + ' (' + (data.previewEngine === 'typst' ? 'Typst' : _t('export.pdfEngineNative')) + ')' : ''}`;
  const changePage = async delta => {
    if (nativeExportPreview.pagePending) return;
    const page = Math.max(1, Math.min(data.pages, nativeExportPreview.page + delta));
    if (page === nativeExportPreview.page) return;
    const generation = nativeExportPreview.generation;
    const controller = new AbortController();
    nativeExportPreview.pageController = controller;
    nativeExportPreview.pagePending = true;
    const taskId = crypto.randomUUID();
    nativeExportPreview.taskId = taskId;
    const deadline = setTimeout(() => { controller.abort(); void window.ReadMDTask.requestCancel(taskId); }, 15000);
    ['export-preview-prev-btn', 'export-preview-next-btn'].forEach(id => { if ($(id)) $(id).disabled = true; });
    let failure = '';
    try {
      if (page !== 1 && data.firstPage && !nativeExportPreview.pageCache.has(page)) {
        window.ReadMDTask.loading(wrapper, 'export.previewGenerating');
        const response = await apiFetch('/api/export/preview', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ key: data.key, page, task_id:taskId }), signal: controller.signal });
        const result = await response.json();
        if (generation !== nativeExportPreview.generation) return;
        if (!response.ok || !result.ok || typeof result.png !== 'string' || !result.png) throw exportSnapshotFailure(result.error_code || 'preview_generation_failed');
        keepPreviewPage(page, result);
      }
      if (generation !== nativeExportPreview.generation) return;
      nativeExportPreview.page = page;
    } catch (error) { failure = error.code || error.message; }
    finally {
      clearTimeout(deadline);
      if (nativeExportPreview.taskId === taskId) nativeExportPreview.taskId = '';
      if (generation === nativeExportPreview.generation) {
        nativeExportPreview.pagePending = false;
        nativeExportPreview.pageController = null;
        renderNativeExportPreview(presetName, options);
        if (failure) {
          if (failure === 'preview_expired') {
            // Re-render this same frozen document. The Rust artifact can be
            // evicted while its lightweight response is still kept by the UI.
            for (const frozen of [exportSnapshotCache, ...exportPreviewSnapshots.values()]) {
              if (frozen?.previewData === data) { frozen.previewData = null; frozen.previewDataBytes = 0; }
            }
            const retry = () => { if (generation === nativeExportPreview.generation) { nativeExportPreview.signature = ''; updateExportLivePreview(); } };
            nativeExportPreview.data = null;
            nativeExportPreview.feedback = {message: _t('error.preview_expired'), key: 'plugin.retry', retry};
            renderPreviewFeedback();
          } else {
            if (pagesMeta) pagesMeta.textContent += ' · ' + _t('export.previewFailed');
            showToast(_t('export.previewFailed'));
          }
        }
      }
    }
  };
  [['export-preview-prev-btn', -1], ['export-preview-next-btn', 1]].forEach(([id, delta]) => {
    const button = $(id); if (!button) return;
    button.classList.toggle('is-visible', data.pages > 1);
    button.disabled = nativeExportPreview.pagePending || (delta < 0 ? nativeExportPreview.page <= 1 : nativeExportPreview.page >= data.pages);
    button.onclick = () => changePage(delta);
  });
}

// Use the real slide compiler rather than paginating Markdown as A4 paper.
// Readiness is tied to the exact frame window and request generation. A late
// ready message from an abandoned format can never reveal old slide content.
function renderPptxExportPreview(data, presetName) {
  const generation = nativeExportPreview.generation;
  $('export-preview-mini-page')?.classList.add('is-native-preview', 'is-slide-preview');
  $('export-preview-card')?.classList.add('is-slide-preview');
  $('export-preview-modal')?.classList.add('is-slide-preview');
  const miniPage = $('export-preview-mini-page'); if (miniPage) miniPage.style.transform = '';
  const style = $('export-preview-dynamic-style'); if (style) style.textContent = '';
  const meta = $('export-preview-paper-meta'); if (meta) meta.textContent = 'PPTX · 16:9 · ' + presetName;
  const modal = $('export-preview-modal');
  const hosts = [[$('export-preview-mini-content'), true]];
  if (modal && !modal.classList.contains('hidden')) hosts.push([modal.querySelector('.export-preview-paper-wrapper'), false]);
  const sync = () => {
    if (generation !== nativeExportPreview.generation) return;
    const page = Math.max(1, Math.min(data.pages, nativeExportPreview.page || 1)); nativeExportPreview.page = page;
    document.querySelectorAll('.export-pptx-frame[data-generation="' + generation + '"]').forEach(frame => {
      frame.contentDocument?.querySelectorAll('.readmd-slide').forEach((slide, index) => { slide.hidden = index !== page - 1; });
    });
    const count = $('export-preview-pages-meta'); if (count) count.textContent = page + ' / ' + data.pages;
    for (const [id, delta] of [['export-preview-prev-btn', -1], ['export-preview-next-btn', 1]]) {
      const button = $(id); if (!button) continue;
      button.classList.add('is-visible'); button.disabled = delta < 0 ? page === 1 : page === data.pages;
      button.onclick = () => { nativeExportPreview.page = page + delta; sync(); };
    }
  };
  for (const [host, mini] of hosts) {
    if (!host || host.querySelector('.export-pptx-frame[data-generation="' + generation + '"]')) continue;
    host.replaceChildren(); host.setAttribute('aria-busy', 'true');
    const frame = document.createElement('iframe'); frame.className = 'export-slide-frame export-pptx-frame is-pending';
    frame.title = 'PPTX'; frame.dataset.generation = String(generation);
    // This preview is static generated markup. It does not execute slide-source
    // scripts, navigate its parent or acquire the parent's document authority.
    frame.setAttribute('sandbox', 'allow-same-origin');
    const loading = document.createElement('div'); host.append(loading); window.ReadMDTask.loading(loading, 'export.previewGenerating');
    let disposed = false, observer;
    const fit = () => {
      const deck = frame.contentDocument?.getElementById('readmd-deck'); if (!deck) return;
      const scale = Math.min(frame.clientWidth / data.width, frame.clientHeight / data.height);
      deck.style.transform = 'translate(' + Math.max(0, (frame.clientWidth - data.width * scale) / 2) + 'px,' + Math.max(0, (frame.clientHeight - data.height * scale) / 2) + 'px) scale(' + scale + ')';
    };
    const dispose = () => { disposed = true; clearTimeout(deadline); observer?.disconnect(); frame.onload = null; };
    const fail = () => {
      if (disposed) return; dispose();
      if (generation !== nativeExportPreview.generation || !host.isConnected) return;
      host.replaceChildren(); host.setAttribute('aria-busy', 'false');
      const message = document.createElement('p'); message.textContent = _t('export.previewFailed');
      const retry = document.createElement('button'); retry.type = 'button'; retry.className = 'tb-btn'; retry.textContent = _t('audit.retryLoad');
      retry.onclick = () => { nativeExportPreview.signature = ''; updateExportLivePreview(); }; host.append(message, retry);
    };
    const deadline = setTimeout(fail, 30000);
    frame._readmdDispose = dispose;
    frame.onload = async () => {
      try {
        const doc = frame.contentDocument;
        if (doc?.querySelectorAll('.readmd-slide').length !== data.pages || !doc.getElementById('readmd-deck')) throw Error('invalid_deck');
        await doc.fonts.ready;
        await Promise.all([...doc.images].map(img => img.decode()));
        if (disposed || generation !== nativeExportPreview.generation || !host.isConnected) return;
        fit(); observer = new ResizeObserver(fit); observer.observe(frame);
        clearTimeout(deadline); loading.remove(); frame.classList.remove('is-pending'); frame.dataset.ready = 'true';
        host.setAttribute('aria-busy', 'false'); sync();
        if (mini) doc.querySelectorAll('a').forEach(link => link.removeAttribute('href'));
        else doc.querySelectorAll('a').forEach(link => { link.target = '_blank'; link.rel = 'noopener noreferrer'; });
      } catch (_) { fail(); }
    };
    frame.srcdoc = data.html; host.append(frame);
  }
}

function renderPresentationExportPreview(data, presetName) {
  const generation = nativeExportPreview.generation;
  const miniPage = $('export-preview-mini-page');
  miniPage?.classList.add('is-native-preview', 'is-slide-preview');
  if (miniPage?.parentElement) miniPage.style.transform = 'scale(' + Math.min(2.5, (miniPage.parentElement.clientWidth - 32) / 110, (miniPage.parentElement.clientHeight - 32) / 61.875) + ')';
  const style = $('export-preview-dynamic-style'); if (style) style.textContent = '';
  const meta = $('export-preview-paper-meta');
  if (meta) meta.textContent = _t('export.fmtSlides') + ' · 16:9 · ' + presetName;
  const fullModal = $('export-preview-modal');
  const hosts = [[$('export-preview-mini-content'), true]];
  if (fullModal && !fullModal.classList.contains('hidden')) hosts.push([fullModal.querySelector('.export-preview-paper-wrapper'), false]);
  for (const [host, mini] of hosts) {
    if (!host || host.querySelector('.export-slide-frame[data-generation="' + generation + '"]')) continue;
    host.replaceChildren(); host.setAttribute('aria-busy', 'true');
    const frame = document.createElement('iframe'); frame.className = 'export-slide-frame';
    frame.title = _t('export.fmtSlides'); frame.dataset.generation = String(generation);
    frame.classList.add('is-pending');
    const loading = document.createElement('div'); host.append(loading);
    window.ReadMDTask.loading(loading, 'export.previewGenerating');
    let deadline;
    const dispose = () => { clearTimeout(deadline); window.removeEventListener('message', receive); };
    const fail = () => {
      dispose();
      if (generation !== nativeExportPreview.generation || !host.isConnected) return;
      host.replaceChildren(); host.setAttribute('aria-busy', 'false');
      const message = document.createElement('p'); message.textContent = _t('export.previewFailed');
      const retry = document.createElement('button'); retry.type = 'button'; retry.className = 'tb-btn'; retry.textContent = _t('audit.retryLoad');
      retry.onclick = () => { nativeExportPreview.signature = ''; updateExportLivePreview(); };
      host.append(message, retry);
    };
    const receive = event => {
      if (event.source !== frame.contentWindow || generation !== nativeExportPreview.generation || String(event.data?.generation) !== String(generation)) return;
      if (event.data.type === 'pres-failed') { fail(); return; }
      if (event.data.type !== 'pres-ready') return;
      dispose(); loading.remove(); frame.classList.remove('is-pending'); frame.dataset.ready = 'true'; host.setAttribute('aria-busy', 'false');
      const deck = frame.contentWindow.deck;
      if (mini) return;
      const sync = () => {
        const slides = deck.getSlides(), current = slides.indexOf(deck.getCurrentSlide());
        const count = $('export-preview-pages-meta'); if (count) count.textContent = (current + 1) + ' / ' + slides.length;
        const prev = $('export-preview-prev-btn'), next = $('export-preview-next-btn');
        if (prev) { prev.classList.add('is-visible'); prev.disabled = deck.isFirstSlide(); prev.onclick = () => deck.prev(); }
        if (next) { next.classList.add('is-visible'); next.disabled = deck.isLastSlide(); next.onclick = () => deck.next(); }
      };
      deck.on('slidechanged', sync); sync();
    };
    frame._readmdDispose = dispose;
    window.addEventListener('message', receive);
    deadline = setTimeout(fail, 30000);
    frame.srcdoc = data.html.replace('</head>', '<meta name="readmd-presentation-request" content="' + generation + '"></head>');
    host.append(frame);
  }
}

function renderSourceExportPreview(data, presetName) {
  $('export-preview-mini-page')?.classList.add('is-native-preview', 'is-source-preview');
  const style = $('export-preview-dynamic-style'); if (style) style.textContent = '';
  const miniPage = $('export-preview-mini-page');
  if (miniPage?.parentElement) miniPage.style.transform = 'scale(' + Math.min(2.5, (miniPage.parentElement.clientWidth - 32) / 110, (miniPage.parentElement.clientHeight - 32) / 148) + ')';
  const label = _t('convert.latex');
  const meta = $('export-preview-paper-meta'); if (meta) meta.textContent = label + ' · ' + presetName;
  const hosts = [$('export-preview-mini-content')];
  if (!$('export-preview-modal')?.classList.contains('hidden')) hosts.push($('export-preview-modal')?.querySelector('.export-preview-paper-wrapper'));
  for (const host of hosts) {
    if (!host) continue;
    const pre = document.createElement('pre'); pre.className = 'export-source-preview';
    const code = document.createElement('code'); code.textContent = data.source; pre.append(code);
    host.replaceChildren(pre); host.setAttribute('aria-busy', 'false');
  }
  const pages = $('export-preview-pages-meta'); if (pages) pages.textContent = label;
  for (const id of ['export-preview-prev-btn', 'export-preview-next-btn']) { const button = $(id); if (button) { button.disabled = true; button.classList.remove('is-visible'); button.onclick = null; } }
}

const epubPreviewFrames = new WeakMap();

function renderEpubExportPreview(data, presetName) {
  const generation = nativeExportPreview.generation;
  const title = _t('export.actualPreview');
  const reuseFrame = host => {
    const frame = host.querySelector('.export-epub-frame');
    const mounted = epubPreviewFrames.get(frame);
    if (!mounted || mounted.generation !== generation || mounted.data !== data) return false;
    // A link can navigate the frame away from the preview document.
    const url = frame.contentDocument?.URL;
    if (url !== 'about:srcdoc' && (mounted.loaded || url !== 'about:blank')) return false;
    frame.title = title;
    return true;
  };
  const createFrame = () => {
    const el = document.createElement('iframe');
    el.className = 'export-epub-frame';
    el.title = title;
    const mounted = { generation, data, loaded: false };
    epubPreviewFrames.set(el, mounted);
    el.addEventListener('load', () => {
      const doc = el.contentDocument;
      if (doc?.URL === 'about:srcdoc') mounted.loaded = true;
      // srcdoc inherits the host URL as its base. A bare #anchor would load
      // that URL inside the frame (blocked by the native CSP), so keep EPUB
      // chapter/footnote navigation in the already loaded viewing document.
      doc?.addEventListener('click',event=>{
        const link=event.target.closest('a[href]'),href=link?.getAttribute('href');
        if(!href?.startsWith('#'))return;
        event.preventDefault();
        let id;try{id=decodeURIComponent(href.slice(1));}catch(_){return;}
        const target=doc.getElementById(id);
        if(!target)return;
        target.scrollIntoView({block:'start'});
        // Fractional device scaling can round the anchor above the viewport.
        // Leave a small reading margin without changing the exported EPUB.
        el.contentWindow.scrollBy(0,-8);
      });
    });
    el.setAttribute('sandbox', 'allow-same-origin');
    el.srcdoc = data.html;
    return el;
  };
  const mini=$('export-preview-mini-content'),miniPage=$('export-preview-mini-page');
  miniPage?.classList.add('is-native-preview');
  if(miniPage?.parentElement)miniPage.style.transform='scale('+Math.min(2.5,(miniPage.parentElement.clientWidth-32)/110,(miniPage.parentElement.clientHeight-32)/148)+')';
  if (mini) {
    if (!reuseFrame(mini)) mini.replaceChildren(createFrame());
    mini.setAttribute('aria-busy', 'false');
  }
  const meta=$('export-preview-paper-meta');if(meta)meta.textContent='EPUB · '+title+' · '+presetName;
  let style=$('export-preview-dynamic-style');if(style)style.textContent='';
  const modal=$('export-preview-modal');if(!modal||modal.classList.contains('hidden'))return;
  const wrapper=modal.querySelector('.export-preview-paper-wrapper');if(!wrapper)return;
  wrapper.setAttribute('aria-busy', 'false');
  if (!reuseFrame(wrapper)) {
    const host = document.createElement('div');
    host.id = 'export-preview-full-page';
    host.className = 'export-epub-preview';
    host.append(createFrame());
    wrapper.replaceChildren(host);
  }
  const count=$('export-preview-pages-meta');if(count)count.textContent='';
  ['export-preview-prev-btn','export-preview-next-btn'].forEach(id=>{const button=$(id);if(button){button.disabled=true;button.classList.remove('is-visible');button.onclick=null;}});
}

const htmlFigurePreview={key:'',source:null,error:'',controller:null};
function htmlExportFigureContent(content,options) {
  const key=JSON.stringify([content,options.figures||{}]);
  if(htmlFigurePreview.key!==key){
    htmlFigurePreview.controller?.abort();const controller=new AbortController();
    Object.assign(htmlFigurePreview,{key,source:null,error:'',controller});
    (async()=>{
      try{
        const prepared=await prepareExportFigures(content,options,controller.signal);
        const r=await apiFetch('/api/diagram/render',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({action:'materialize',content,figures:prepared.figures}),signal:controller.signal});
        const data=await r.json();if(!data.ok)throw new Error(apiMessage(data,'reader.diagramRenderFailed'));
        if(htmlFigurePreview.key===key)htmlFigurePreview.source=data.content;
      }catch(e){if(!controller.signal.aborted&&htmlFigurePreview.key===key)htmlFigurePreview.error=e.message;}
      finally{if(!controller.signal.aborted&&htmlFigurePreview.key===key&&state.export.fmt==='html')updateExportLivePreview();}
    })();
  }
  if(htmlFigurePreview.source!==null)return htmlFigurePreview.source;
  for(const host of [$('export-preview-mini-content'),$('export-preview-modal')?.querySelector('.export-preview-paper-wrapper')]){
    if(!host)continue;
    if(htmlFigurePreview.error){host.replaceChildren(document.createTextNode(htmlFigurePreview.error));host.setAttribute('aria-busy','false');}
    else window.ReadMDTask.loading(host,'export.previewGenerating');
  }
  return null;
}
function updateExportLivePreview() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const fmt = state.export.fmt || 'pdf';
  const opts = effectiveExportOptions(collectExportOptions());
  // TeX source export supports typed spacing; its browser-only mock page is
  // not a TeX renderer. Do not present that approximation as a verified layout.
  const spacing=window.ReadMDPublication?.lineSpacing,tracking=window.ReadMDPublication?.tracking,baseline=window.ReadMDPublication?.baseline,spacingError=spacing?.validateExport($('export-opts'))===false||tracking?.validateExport($('export-opts'))===false||baseline?.validateExport($('export-opts'))===false?'error.publication_local_style_invalid':spacing?.issue(opts,fmt==='tex'?'html':fmt,opts.pdf?.engine)||tracking?.issue(opts,fmt)||baseline?.issue(opts,fmt,opts.pdf?.engine)||(fmt==='epub'&&(!validateEpubNumericControls()?'error.epub_invalid_options':expEpubNumericIssue(opts)));
  if(spacingError){cancelNativeExportPreview();const message=_t(spacingError);for(const id of ['export-preview-mini-content','export-preview-paper-meta']){const target=$(id);if(target){target.textContent=message;target.setAttribute('aria-busy','false');}}const wrapper=$('export-preview-modal')?.querySelector('.export-preview-paper-wrapper');if(wrapper){wrapper.textContent=message;wrapper.setAttribute('aria-busy','false');}return;}
  let content = currentExportContent();
  if(!exportProfileIsCurrent(content)){
    cancelNativeExportPreview();
    for(const id of ['export-preview-mini-content','export-preview-paper-meta']){const target=$(id);if(target){target.textContent=_t('export.inputsChanged');target.setAttribute('aria-busy','false');}}
    return;
  }
  if(state.editing&&state.pvPublication)schedulePreview();
  const badge = $('export-preview-badge');
  const sel = $('exp-preset');
  const presetName = (sel && sel.selectedIndex >= 0) ? sel.options[sel.selectedIndex].text : (_t('export.presetDefault') || '');
  const fmtLabel = imageExport(fmt) ? _t(fmt === 'png' ? 'export.fmtPngLong' : 'export.fmtPngPages') :
    fmt === 'presentation' ? (_t('export.fmtSlides') || 'Slides') : fmt.toUpperCase();
  if (badge) badge.textContent = fmtLabel + ' · ' + presetName;
  renderExportPresetCards();

  const docTitle = currentExportName();
  if (window.READMD_ENGINE === 'rust' && SNAPSHOT_EXPORT_FORMATS.has(fmt)) {
    requestNativeExportPreview(fmt, opts, content, docTitle, presetName);
    return;
  }
  cancelNativeExportPreview();
  if(fmt==='html'&&/(?:`{3,}|~{3,})\s*(?:vega(?:-lite)?|mermaid|chart(?:js|\.js)?|graphviz|viz|dot|tikz|plantuml|puml|wavedrom|bitfield|wsd|d2|ditaa)\b/i.test(content)){
    content=htmlExportFigureContent(content,opts);if(content===null)return;
  }else{htmlFigurePreview.controller?.abort();Object.assign(htmlFigurePreview,{key:'',source:null,error:'',controller:null});}

  renderBrowserExportPreview(fmt, opts, content, presetName);
}

function renderBrowserExportPreview(fmt, opts, content, presetName) {
  const _t = (key, params) => window.i18n ? window.i18n.t(key, params) : key;
  // 注入或更新动态样式表
  let styleEl = $('export-preview-dynamic-style');
  if (!styleEl) {
    styleEl = document.createElement('style');
    styleEl.id = 'export-preview-dynamic-style';
    document.head.appendChild(styleEl);
  }
  styleEl.textContent = generateExportPreviewCss(opts, fmt);

  const isHtmlMode = fmt === 'html';
  $('export-preview-mini-page')?.classList.toggle('is-html-preview', isHtmlMode);
  const fullProt = protectMath(content || '');
  const fullParsedHtml = marked.parse(fullProt.src, { gfm: true, breaks: isHtmlMode });
  const restoredFullHtml = restoreMath(fullParsedHtml, fullProt.saved);

  const pageHtmlList = isHtmlMode ? [restoredFullHtml] : paginateHtmlIntoExportSheets(restoredFullHtml, opts);
  const totalPages = pageHtmlList.length;

  const paperMeta = $('export-preview-paper-meta');
  if (paperMeta) {
    const page = opts.page || {};
    const sz = page.size || 'A4';
    const ori = (page.orientation === 'landscape') ? (_t('export.orientationLandscape') || '') : (_t('export.orientationPortrait') || '');
    const pageText = isHtmlMode ? 'HTML Web' : (_t('reader.totalPage', { total: totalPages }) || `共 ${totalPages} 页`);
    paperMeta.textContent = `${sz} · ${ori} · ${pageText} · ${presetName}`;
  }

  // Mini Preview 侧边栏预览
  const miniHost = $('export-preview-mini-content');
  if (miniHost) {
    miniHost.setAttribute('aria-busy','false');
    miniHost.innerHTML = pageHtmlList[0] || restoredFullHtml;
    if (isHtmlMode) ReadMDExportHtmlLayout.mount(miniHost, opts.htmlLayout, { links: false, contentsLabel: _t('tabs.toc'), tone: opts.htmlTheme });
    renderMath(miniHost);
    const miniPage = $('export-preview-mini-page');
    const viewport = miniPage && miniPage.parentElement;
    if (viewport) miniPage.style.transform = 'scale(' + Math.min(2.5, (viewport.clientWidth - 32) / 110, (viewport.clientHeight - 32) / 148) + ')';
  }

  // Full Modal Preview 真实多页排版渲染
  const fullModal = $('export-preview-modal');
  if (fullModal && !fullModal.classList.contains('hidden')) {
    const wrapper = fullModal.querySelector('.export-preview-paper-wrapper');
    if (wrapper) {
      wrapper.setAttribute('aria-busy','false');
      // Keep the stable full-page host in the DOM.  Besides preserving CSS
      // hooks, this makes the preview accessible to keyboard/screen-reader
      // clients and avoids tests or extensions losing their target after a
      // style refresh.
      wrapper.innerHTML = '<div id="export-preview-full-page" class="export-preview-full-page"></div>';
      const fullPageHost = wrapper.querySelector('#export-preview-full-page');

      const esc = s => String(s || '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

      pageHtmlList.forEach((pageHtml, index) => {
        const sheet = document.createElement('div');
        sheet.className = isHtmlMode ? 'export-preview-page-sheet export-preview-html-sheet' : 'export-preview-page-sheet';
        sheet.dataset.page = (index + 1).toString();

        if (!isHtmlMode) {
          const headerEl = document.createElement('div');
          headerEl.className = 'export-page-header';
          headerEl.textContent = (opts.header || {}).text || '';
          headerEl.style.justifyContent = ({ left: 'flex-start', center: 'center', right: 'flex-end' })[(opts.header || {}).align] || 'flex-start';
          if (headerEl.textContent) sheet.appendChild(headerEl);
        }

        const bodyEl = document.createElement('div');
        bodyEl.className = 'export-page-body';
        bodyEl.innerHTML = pageHtml;
        if (isHtmlMode) ReadMDExportHtmlLayout.mount(bodyEl, opts.htmlLayout, { contentsLabel: _t('tabs.toc'), tone: opts.htmlTheme });
        sheet.appendChild(bodyEl);

        if (!isHtmlMode) {
          const footerEl = document.createElement('div');
          footerEl.className = 'export-page-footer';
          const footer = opts.footer || {};
          footerEl.innerHTML = `<span>${esc(footer.text)}</span><span>${footer.pageNumbers !== false ? index + 1 : ''}</span>`;
          if (footer.text || footer.pageNumbers !== false) sheet.appendChild(footerEl);
        }

        fullPageHost.appendChild(sheet);
        renderMath(bodyEl);
      });

      const pagesMeta = $('export-preview-pages-meta');
      if (pagesMeta) {
        pagesMeta.textContent = (window.i18n ? window.i18n.t('export.previewPagesMeta', { total: totalPages }) : '') || `共 ${totalPages} 页`;
      }
      const prevBtn = $('export-preview-prev-btn');
      const nextBtn = $('export-preview-next-btn');
      if (prevBtn && nextBtn) {
        if (totalPages > 1) {
          prevBtn.classList.add('is-visible');
          nextBtn.classList.add('is-visible');
          let curIdx = 0;
          prevBtn.onclick = () => {
            const sheets = fullPageHost.querySelectorAll('.export-preview-page-sheet');
            if (curIdx > 0) {
              curIdx--;
              sheets[curIdx]?.scrollIntoView({ behavior: 'smooth', block: 'start' });
            }
          };
          nextBtn.onclick = () => {
            const sheets = fullPageHost.querySelectorAll('.export-preview-page-sheet');
            if (curIdx < sheets.length - 1) {
              curIdx++;
              sheets[curIdx]?.scrollIntoView({ behavior: 'smooth', block: 'start' });
            }
          };
        } else {
          prevBtn.classList.remove('is-visible');
          nextBtn.classList.remove('is-visible');
        }
      }
    }
  }
  if (fmt === 'html') awaitHtmlExportPreview();
}

function awaitHtmlExportPreview() {
  const generation = nativeExportPreview.generation;
  const modal = $('export-preview-modal');
  const hosts = [$('export-preview-mini-content')];
  if (modal && !modal.classList.contains('hidden')) hosts.push(modal.querySelector('.export-preview-paper-wrapper'));
  for (const host of hosts) {
    if (!host) continue;
    awaitHtmlPreviewSurface(host, host, generation);
  }
}

function awaitHtmlPreviewSurface(host, root, generation) {
  const ticket = {}; host._readmdHtmlReady = ticket;
  delete host.dataset.ready; host.setAttribute('aria-busy', 'true'); host.classList.add('export-html-pending');
  const loading = document.createElement('div'); loading.className = 'export-html-loading';
  host.append(loading); window.ReadMDTask.loading(loading, 'export.previewGenerating');
  const images = [...root.querySelectorAll('img')];
  const current = () => generation === nativeExportPreview.generation && root.isConnected && host.isConnected && host._readmdHtmlReady === ticket;
  const mathReady = async () => {
    if (typeof mathReadyPromise !== 'undefined' && mathReadyPromise) await mathReadyPromise;
    if (typeof mathTypesetQueue !== 'undefined') await mathTypesetQueue;
    while (current() && root.querySelector('.readmd-dsl-math:not([data-readmd-ready]), .readmd-model-math:not([data-readmd-ready]), [data-readmd-busy]')) await new Promise(resolve => setTimeout(resolve, 25));
    if (root.querySelector('[data-readmd-ready="error"], [data-mml-node="merror"], [data-mjx-error]')) throw Error('math_preview_failed');
  };
  // Discover fonts before reading FontFaceSet.ready; it can otherwise still
  // describe the preceding format before this DOM has participated in layout.
  void root.offsetWidth;
  let deadline;
  Promise.race([
    Promise.all([root.ownerDocument.fonts?.ready, mathReady(), ...images.map(img => img.decode())]),
    new Promise((_, reject) => { deadline = setTimeout(() => reject(Error('preview_timeout')), 15000); }),
  ]).then(() => {
    if (current()) { host.dataset.ready = 'true'; host.setAttribute('aria-busy', 'false'); }
  }, () => {
    if (!current()) return;
    host.replaceChildren(); host.setAttribute('aria-busy', 'false');
    const message = document.createElement('p'); message.textContent = _t('export.previewFailed');
    const retry = document.createElement('button'); retry.type = 'button'; retry.className = 'tb-btn'; retry.textContent = _t('audit.retryLoad');
    retry.onclick = () => { nativeExportPreview.signature = ''; updateExportLivePreview(); }; host.append(message, retry);
  }).finally(() => { clearTimeout(deadline); if (current()) { loading.remove(); host.classList.remove('export-html-pending'); } });
}

function expFieldApplicable(f, secFmts, fmt) {
  if(f.type==='tracking')return fmt==='docx'||state.export.options?.typography?.trackingPt!=null;
  if(f.type==='baseline')return fmt==='docx'||fmt==='pdf'&&(!state.export.options?.pdf?.engine||['rust','typst'].includes(state.export.options.pdf.engine))||state.export.options?.typography?.baselineShiftPt!=null;
  if(f.type==='lineSpacing')return ['pdf','docx','html'].includes(fmt)||['epub','tex','presentation'].includes(fmt)&&state.export.options?.typography?.lineSpacing!=null;
  if(['tex','presentation'].includes(fmt)&&/^(?:typography|footnotes)\./.test(f.k))return false;
  if(fmt==='pdf'&&f.engines&&!f.engines.includes(state.export.options?.pdf?.engine||'rust'))return false;
  if(f.k==='footnotes.position'&&exportProfileSession()?.hasBindings)return false;
  if(f.k==='footnotes.title'&&effectiveExportOptions(state.export.options||{}).footnotes?.position!=='document')return false;
  if((f.k==='toc.depth'||f.k==='toc.leader')&&fmt!=='epub'&&!state.export.options?.toc?.enabled)return false;
  const fmts = f.fmts || secFmts || ['pdf', 'docx', 'html'];
  if (imageExport(fmt)) return !f.k.startsWith('pdf.') && fmts.includes('pdf');
  return fmts.includes(fmt);
}

function renderExportSections(preserveSections = false) {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const fmt = state.export.fmt || 'pdf';
  const host = $('export-opts');
  exportNumberingControl?.destroy();exportNumberingControl=null;
  const sectionState = preserveSections ? new Map([...host.querySelectorAll('.exp-sec')].map(section => [section.dataset.section, section.classList.contains('open')])) : null;
  const focusedKey = preserveSections && host.contains(document.activeElement) ? document.activeElement.dataset.k : null;
  const texPdf=fmt==='pdf'&&['xelatex','pdflatex'].includes(state.export.options?.pdf?.engine);
  $('export-modal')?.querySelector('.exp-ai-style-card')?.classList.toggle('hidden',texPdf);
  host.textContent = '';
  const sections = getExportSections();
  let renderedCount = 0;

  sections.forEach(sec => {
    const secFmts = sec.fmts || ['pdf', 'docx', 'html'];
    if (secFmts.indexOf(fmt) < 0) return;
    const fields = sec.fields || [];
    const applicable = sec.headingRows || sec.publicationMetadata ? (secFmts.indexOf(fmt) >= 0)
      : fields.some(f => expFieldApplicable(f, secFmts, fmt));
    if (!applicable) return;

    const wrap = document.createElement('div');
    wrap.className = 'exp-sec'; // 默认折叠，点击标题展开
    wrap.dataset.section = sec.publicationMetadata ? 'publication-metadata' : sec.headingRows ? 'headings' : fields[0]?.k || sec.title;
    if (sectionState?.has(wrap.dataset.section) ? sectionState.get(wrap.dataset.section) : renderedCount === 0) wrap.classList.add('open');
    renderedCount++;

    const head = document.createElement('button');
    head.type = 'button';
    head.className = 'exp-sec-head';
    head.innerHTML = '<span class="exp-arrow">&#9654;</span>' + sec.title;
    const body = document.createElement('div');
    body.className = 'exp-sec-body';
    if (sec.publicationMetadata) {
      window.ReadMDPublicationMetadata?.mountExport(body, state.export.options || {}, () => {
        state.export.options = collectExportOptions();
        const select = $('exp-preset'); if (select) select.value = '__custom__';
        state.export.selectedPreset = '__custom__'; updateExportLivePreview();
      });
    } else if (sec.headingRows) {
      for (let i = 1; i <= 6; i++) {
        const row = document.createElement('div');
        row.className = 'exp-field full exp-h-row';
        row.innerHTML =
          '<label>H' + i + '</label>' +
          '<input type="number" data-k="headings.h' + i + '.size" min="8" max="40" title="' + (_t('export.bodySize') || '') + '">' +
          '<input type="color" data-k="headings.h' + i + '.color" title="' + (_t('export.bodyColor') || '') + '">' +
          '<label class="exp-check">' + (_t('export.bold') || '') + '<input type="checkbox" data-k="headings.h' + i + '.bold"></label>' +
          '<select data-k="headings.h' + i + '.align"></select>';
        EXPORT_ALIGNS.forEach(a => row.querySelector('select').add(new Option(_t({left:'export.alignLeft',center:'export.alignCenter',right:'export.alignRight',justify:'export.alignJustify'}[a]), a)));
        body.appendChild(row);
        if(!texPdf) {
          const extra=document.createElement('details');extra.className='exp-heading-extra';
          const summary=document.createElement('summary');summary.textContent=_t('export.headingPagination',{level:i});extra.append(summary);
          const group=document.createElement('div');group.className='exp-heading-fields';
          for(const field of [
            {k:`headings.h${i}.before`,label:_t('export.headingBefore'),type:'number',min:0,max:60,default:12},
            {k:`headings.h${i}.after`,label:_t('export.headingAfter'),type:'number',min:0,max:40,default:6},
            {k:`headings.h${i}.pageBreakBefore`,label:_t('export.chapterPageBreak'),type:'checkbox',default:false},
            ...((fmt==='docx'||fmt==='html'||fmt==='epub'||fmt==='pdf'&&state.export.options?.pdf?.engine==='typst')?[
              {k:`headings.h${i}.keepNext`,label:_t('export.keepNext'),type:'checkbox',default:true},
              {k:`headings.h${i}.keepLines`,label:_t('export.keepLines'),type:'checkbox',default:true},
            ]:[]),
          ])group.append(expFieldEl(field));
          extra.append(group);body.append(extra);
        }
      }
      exportNumberingControl=mountExportNumbering(body);
    } else {
      const profile = exportProfileSession();
      if (profile?.hasKinds && fields.some(f => f.k?.startsWith('footnotes.'))) {
        const row = document.createElement('label'); row.className = 'exp-field full';
        const select = document.createElement('select'); select.className='modal-select';select.dataset.profileKind='';
        select.setAttribute('aria-label',_t('export.notePlacement'));
        for (const [kind,key] of [['footnote','export.noteFootnotes'],['endnote','export.noteEndnotes']]) select.add(new Option(_t(key),kind));
        select.value=profile.kind();select.onchange=()=>{profile.selectKind(select.value);renderExportSections(true);};
        row.append(select);body.append(row);
      }
      fields.forEach(f => {
        if (!expFieldApplicable(f, secFmts, fmt)) return;
        body.appendChild(expFieldEl(f));
      });
    }
    head.addEventListener('click', () => wrap.classList.toggle('open'));
    wrap.appendChild(head);
    wrap.appendChild(body);
    host.appendChild(wrap);
  });
  applyExportOptionsToDom();

  // 绑定配置项实时变动事件
  host.querySelectorAll('input, select').forEach(el => {
    if (el.dataset.profileKind!==undefined) return;
    if (el.closest('#publication-metadata-export')||el.closest('[data-line-spacing-control]')||el.closest('[data-publication-numbering]')) return;
    const onValChange = () => {
      if (EXPORT_EPUB_NUMERIC[el.dataset.k]) delete el.dataset.epubNumericInvalid;
      if (el.dataset.k?.startsWith('footnotes.')) {
        const profile = exportProfileSession();
        const value = el.type==='checkbox'?el.checked:el.type==='number'?(el.value.trim()===''?null:Number(el.value)):el.value;
        if (profile) profile.change(el.dataset.k,value);
      }
      state.export.options = collectExportOptions();
      if (['cover.enabled', 'page.differentOddEven', 'table.style', 'table.banded'].includes(el.dataset.k)) applyExportOptionsToDom();
      const sel = $('exp-preset');
      if (sel) sel.value = '__custom__';
      state.export.selectedPreset = '__custom__';
      if (el.dataset.k === 'pdf.engine'||el.dataset.k==='footnotes.position'||el.dataset.k==='toc.enabled') renderExportSections(true);
      else updateExportLivePreview();
    };
    el.addEventListener('input', onValChange);
    el.addEventListener('change', onValChange);
  });

  if (focusedKey) [...host.querySelectorAll('[data-k]')].find(el => el.dataset.k === focusedKey)?.focus({preventScroll:true});
  updateExportLivePreview();
}



function expFieldEl(f) {
  const box = document.createElement('div');
  box.className = 'exp-field' + (f.full ? ' full' : '');
  if(f.type==='tracking'||f.type==='baseline'){
    window.ReadMDPublication[f.type].mount(box,{style:state.export.options?.typography||{},getFormat:()=>({format:state.export.fmt,engine:state.export.options?.pdf?.engine}),onChange:()=>{
      state.export.options=collectExportOptions();const select=$('exp-preset');if(select)select.value='__custom__';state.export.selectedPreset='__custom__';updateExportLivePreview();
    }});return box;
  }
  if(f.type==='lineSpacing'){
    window.ReadMDPublication.lineSpacing.mount(box,{scope:'global',style:state.export.options?.typography||{},getFormat:()=>({format:state.export.fmt,engine:state.export.options?.pdf?.engine}),onChange:()=>{
      state.export.options=collectExportOptions();const select=$('exp-preset');if(select)select.value='__custom__';state.export.selectedPreset='__custom__';
      updateExportLivePreview();
    }});return box;
  }
  const fieldId = 'exp-field-' + f.k.replace(/[^a-z0-9_-]+/ig, '-') + '-' + Math.random().toString(36).slice(2, 7);
  let inner = '<label for="' + fieldId + '">' + f.label + '</label>';
  if (f.type === 'select') {
    inner += '<select id="' + fieldId + '" data-k="' + f.k + '">' + (f.opts || []).map(o =>
      '<option value="' + (Array.isArray(o) ? o[0] : o) + '">' + (Array.isArray(o) ? o[1] : o) + '</option>'
    ).join('') + '</select>';
  } else if (f.type === 'note') {
    const p = document.createElement('p');
    p.className = 'exp-note';
    p.textContent = f.label;
    box.appendChild(p);
    return box;
  } else if (f.type === 'checkbox') {
    inner = '<label class="exp-check"><input id="' + fieldId + '" type="checkbox" data-k="' + f.k + '"> ' + f.label + '</label>';
  } else if (f.type === 'color') {
    inner += '<input id="' + fieldId + '" type="color" data-k="' + f.k + '">';
  } else if (f.type === 'number') {
    inner += '<input id="' + fieldId + '" type="number" data-k="' + f.k + '" min="' + (f.min != null ? f.min : '') + '" max="' + (f.max != null ? f.max : '') + '" step="' + (f.step != null ? f.step : '1') + '">';
  } else {
    inner += '<input id="' + fieldId + '" type="text" data-k="' + f.k + '">';
  }
  box.innerHTML = inner;
  if (f.default !== undefined) box.querySelector('[data-k]')?.setAttribute('data-default', JSON.stringify(f.default));
  if(f.maxLength!==undefined)box.querySelector('input')?.setAttribute('maxlength',String(f.maxLength));
  if(f.k==='footnotes.restart'&&(state.export.fmt==='epub'||state.export.fmt==='pdf'&&state.export.options?.footnotes?.position==='document')){
    const page=box.querySelector('option[value="page"]');if(page)page.disabled=true;
  }
  if (f.type === 'asset') {
    const input=box.querySelector('input');input.title=i18n.t('slash.imageDesc');
    const row=document.createElement('div');row.className='exp-asset';input.replaceWith(row);row.append(input);
    const button=document.createElement('button');button.type='button';button.className='btn icon-btn';button.textContent='…';button.title=i18n.t('editor.image');button.setAttribute('aria-label',i18n.t('editor.image'));
    button.onclick=async()=>{
      try {
      if (hasPy && typeof py.choose_any_file==='function') {
        const file=await py.choose_any_file();if(file){input.value=file;input.dispatchEvent(new Event('change',{bubbles:true}));}
      } else {
        const picker=document.createElement('input');picker.type='file';picker.accept='image/png,image/jpeg,image/gif,image/svg+xml';
        picker.onchange=()=>{const file=picker.files?.[0];if(!file)return;if(file.size>25*1024*1024){showToast(i18n.t('error.epub_cover'));return;}const reader=new FileReader();reader.onload=()=>{if(!input.isConnected)return;input.value=String(reader.result);input.dispatchEvent(new Event('change',{bubbles:true}));};reader.readAsDataURL(file);};picker.click();
      }
      } catch (_) { showToast(i18n.t('error.epub_cover')); }
    };row.append(button);
  }
  return box;
}

function applyExportOptionsToDom() {
  const opts = state.export.options || {};
  document.querySelectorAll('#export-opts [data-k]').forEach(el => {
    if(el.dataset.k==='page.differentFirstPage')el.dataset.default=JSON.stringify(!!opts.cover?.enabled);
    const profile = el.dataset.k.startsWith('footnotes.') && exportProfileSession();
    const v = (profile ? profile.display(el.dataset.k) : expGet(opts, el.dataset.k)) ?? (el.dataset.default !== undefined ? JSON.parse(el.dataset.default) : {'figures.style':'original','figures.widthMm':89,'figures.fontSizePt':7}[el.dataset.k]);
    if (profile) {el.title=i18n.t('pm.inherit');el.dataset.profileNote='';}
    if (profile && el.dataset.k==='footnotes.lineHeight') {
      const spacing=profile.display('footnotes.lineSpacing');
      el.placeholder='';
      if(spacing){
        const key={exact:'export.lineSpacingExact',atLeast:'export.lineSpacingAtLeast',multiple:'export.lineSpacingMultiple'}[spacing.mode];
        const description=i18n.t(key)+' · '+(spacing.mode==='multiple'?spacing.multiple:spacing.pt+' pt');
        el.value='';el.placeholder=description;el.title=i18n.t('pm.inherit')+' · '+description;
        return;
      }
    }
    const numeric = EXPORT_EPUB_NUMERIC[el.dataset.k];
    if (numeric) {
      // An empty field stays sparse; the placeholder explains its effective
      // value without converting the inherited value into an author override.
      const inherited = (numeric.inherit && (expGet(opts, numeric.inherit) ?? expGet(state.export.defaults, numeric.inherit))) ?? numeric.fallback;
      el.placeholder = i18n.t('pm.inherit') + ' · ' + inherited + numeric.unit;
      el.title = el.placeholder;
      el.value = v == null ? '' : String(v);
      if (v != null && (typeof v !== 'number' || !Number.isFinite(v))) el.dataset.epubNumericInvalid = JSON.stringify(v);
      else delete el.dataset.epubNumericInvalid;
      return;
    }
    if (v === undefined || v === null) return;
    // A native value outside the convenience slider/list remains visible and
    // untouched. Merely opening/collecting this control must not clamp it.
    if (profile && el.type==='number' && typeof v==='number') {
      if (el.min!=='' && v<Number(el.min)) el.min=String(v);
      if (el.max!=='' && v>Number(el.max)) el.max=String(v);
    }
    if (profile && el.tagName==='SELECT' && typeof v==='string' && !Array.from(el.options).some(o=>o.value===v)) el.add(new Option(v,v));
    // Preserve an explicit stored tag even when it is outside the short list.
    if (el.dataset.k === 'epub.language' && typeof v === 'string' && v && !Array.from(el.options).some(o => o.value === v)) el.add(new Option(v, v));
    if (el.type === 'checkbox') el.checked = !!v;
    else el.value = v;
  });
  if (state.export.fmt === 'pptx') {
    for (const key of ['headerBg', 'headerColor', 'banded', 'bandColor']) {
      const control = document.querySelector('#export-opts [data-k="table.' + key + '"]');
      if (!control) continue;
      const hidden = opts.table?.style === 'three-line' || (key === 'bandColor' && !opts.table?.banded);
      control.disabled = hidden;
      control.closest('.exp-field').hidden = hidden;
    }
  }
  window.ReadMDPublication?.lineSpacing.refreshExport($('export-opts'),opts.typography);
  window.ReadMDPublication?.tracking.refreshExport($('export-opts'),opts.typography);
  window.ReadMDPublication?.baseline.refreshExport($('export-opts'),opts.typography);
  validateEpubNumericControls();
  for(const key of ['header.evenText','footer.evenText']){
    const el=document.querySelector('#export-opts [data-k="'+key+'"]');
    if(el){el.disabled=!opts.page?.differentOddEven;el.closest('.exp-field').hidden=el.disabled;}
  }
}

function collectExportOptions() {
  // Fields absent from the current format still belong to the selected preset.
  const opts = expDeepMerge(state.export.defaults, state.export.options);
  document.querySelectorAll('#export-opts [data-k]').forEach(el => {
    if (el.dataset.profileNote!==undefined && exportProfileSession()) return;
    let v;
    if (EXPORT_EPUB_NUMERIC[el.dataset.k]) {
      if (el.dataset.epubNumericInvalid !== undefined) v = JSON.parse(el.dataset.epubNumericInvalid);
      else if (el.validity?.badInput) v = el.value || 'invalid';
      else if (el.value.trim() === '') {
        if (opts.epub) delete opts.epub[el.dataset.k.slice(5)];
        return;
      } else {
        v = Number(el.value);
        if (!Number.isFinite(v)) v = el.value;
      }
      expSet(opts, el.dataset.k, v); return;
    }
    if (el.type === 'checkbox') v = el.checked;
    else if (el.type === 'number') {
      v = parseFloat(el.value);
      if (!Number.isFinite(v)) v = expGet(opts, el.dataset.k) ?? (Number(el.min) || 0);
      if (el.min !== '') v = Math.max(Number(el.min), v);
      if (el.max !== '') v = Math.min(Number(el.max), v);
    }
    else v = el.value;
    if (el.dataset.k === 'epub.language' && v === '') {
      if (opts.epub) delete opts.epub.language;
      return;
    }
    // Displaying shared defaults must not materialize optional overrides in
    // old presets. Explicit changes, including a return to a default, persist.
    if(expGet(opts,el.dataset.k)===undefined&&el.dataset.default!==undefined&&v===JSON.parse(el.dataset.default))return;
    expSet(opts, el.dataset.k, v);
  });
  if (opts.footnotes?.position === 'document' && !opts.footnotes.title?.trim()) {
    opts.footnotes.title = i18n.t('export.noteEndnotes');
  }
  opts.calloutTitles = Object.fromEntries(['note', 'tip', 'important', 'warning', 'caution'].map(kind =>
    [kind, i18n.t('reader.callout' + kind[0].toUpperCase() + kind.slice(1))]));
  window.ReadMDPublication?.lineSpacing.collectExport(opts,$('export-opts'));
  window.ReadMDPublication?.tracking.collectExport(opts,$('export-opts'));
  window.ReadMDPublication?.baseline.collectExport(opts,$('export-opts'));
  const raw = window.ReadMDPublicationMetadata?.collectExport(opts) || opts;
  return exportProfileSession()?.collect(raw) || raw;
}

// AI providers sometimes return a flat dotted object while the exporter uses
// nested options. Normalize both forms and drop unknown keys before merging so
// a model cannot mutate unrelated export state.
function normalizeExportAiPayload(value) {
  const allowed = new Set(['typography', 'headings', 'table', 'page', 'epub']);
  const ALLOWED_EPUB_KEYS = new Set([
    'title', 'author', 'publisher', 'isbn', 'language', 'cover',
    'splitLevel', 'fontSize', 'lineHeight', 'marginV', 'marginH',
    'css', 'toc', 'generateToc'
  ]);
  const out = {};
  const visit = (obj, prefix = '') => {
    if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return;
    Object.entries(obj).forEach(([key, val]) => {
      const full = prefix ? prefix + '.' + key : key;
      if (full.includes('.')) {
        const parts = full.split('.');
        if (!allowed.has(parts[0]) || parts.length > 4) return;
        if (parts[0] === 'epub' && !ALLOWED_EPUB_KEYS.has(parts[1])) return;
        expSet(out, full, val);
      } else if (allowed.has(key) && val && typeof val === 'object' && !Array.isArray(val)) {
        visit(val, full);
      }
    });
  };
  visit(value);
  return out;
}

function exportPresetOptions(name) {
  if (name === '__custom__') return state.export.options || {};
  const preset = name === '__default__' ? {} : (state.export.presets[name] || state.export.custom[name] || {});
  return expDeepMerge(state.export.defaults, preset);
}

const EXPORT_FORMAT_DEFAULTS = { html: 'web_reading', pptx: 'pptx-confluence', png: 'image_clean', 'png-pages': 'image_clean' };

function presetFitsFormat(name, format) {
  const entry = state.export.catalog?.find(profile => profile.id === name);
  if (entry) return entry.formats.includes(format);
  const customFormat = state.export.custom?.[name]?.presetFormat;
  return !customFormat || customFormat === format;
}

function rememberExportFormat(next) {
  if (state.export.fmt === next) return;
  state.export.formatChoices ||= new Map();
  const previous = { preset: $('exp-preset').value, options: state.export.options };
  state.export.formatChoices.set(state.export.fmt, previous);
  const remembered = state.export.formatChoices.get(next);
  const fallback = EXPORT_FORMAT_DEFAULTS[next] || '__default__';
  const fits = previous.preset && previous.preset !== '__default__' && presetFitsFormat(previous.preset, next);
  state.export.fmt = next;
  if (remembered || (fits && previous.preset !== '__custom__')) {
    const choice = remembered || previous;
    state.export.selectedPreset = choice.preset;
    state.export.options = choice.options;
  } else if (previous.preset === '__custom__' || (!fits && fallback === '__default__' && previous.preset !== '__default__')) {
    // Carry shared typography across formats without bringing along a slide
    // theme, a website layout, or a preset's format restriction.
    const shared = { ...previous.options };
    for (const key of ['htmlLayout', 'htmlTheme', 'pptxLayout', 'transition', 'pptxTitleFade', 'presetFormat']) delete shared[key];
    state.export.selectedPreset = '__custom__';
    state.export.options = expDeepMerge(exportPresetOptions(fallback), shared);
  } else {
    state.export.selectedPreset = fallback;
    state.export.options = exportPresetOptions(fallback);
  }
  exportProfileSession()?.selectPreset(state.export.options);
}

function renderExportPresetSelect() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const sel = $('exp-preset');
  sel.textContent = '';
  const presetNames = getExportPresetNames();
  const catalog=state.export.catalog||[],fmt=state.export.fmt||'pdf';
  const entries = new Map(catalog.map(profile => [profile.id, profile]));
  const last = state.export.last;
  const remembered = state.export.selectedPreset || last?.preset;
  const names = Object.keys(state.export.presets || {}).filter(name =>
    presetFitsFormat(name, fmt) && (!entries.get(name)?.legacy || name === remembered));
  sel.appendChild(new Option(_t('export.presetDefault') || 'Default', '__default__'));
  const categories=[['common','export.presetsCommon'],['book','export.presetsBook'],['academic','export.presetsAcademic']];
  const added = new Set();
  for (const name of names.filter(name => entries.get(name)?.names)) {
    sel.appendChild(new Option(presetNames[name] || name, name));
    added.add(name);
  }
  categories.forEach(([category,key])=>{
    const members=names.filter(n=>!added.has(n) && entries.get(n)?.category===category);
    if(!members.length)return;
    const group=document.createElement('optgroup');group.label=_t(key);
    members.forEach(n=>{group.append(new Option(presetNames[n]||n,n));added.add(n);});sel.append(group);
  });
  names.filter(n=>!added.has(n)).forEach(n=>sel.append(new Option(presetNames[n]||n,n)));
  const customNames = Object.keys(state.export.custom || {}).filter(name => {
    if (Object.hasOwn(state.export.presets, name)) return false;
    const format = state.export.custom[name]?.presetFormat;
    return !format || format === fmt;
  });
  if(customNames.length){const group=document.createElement('optgroup');group.label=_t('export.presetCustom');customNames.forEach(n=>group.append(new Option(n,n)));sel.append(group);}
  sel.appendChild(new Option(_t('export.presetCustom') || '', '__custom__'));

  sel.value = remembered && [...sel.options].some(o => o.value === remembered)
    ? remembered
    : (last ? '__custom__' : '__default__');
  if(remembered&&sel.value!==remembered){sel.value='__custom__';state.export.selectedPreset='__custom__';}
  sel.onchange = () => {
    const v = sel.value;
    state.export.selectedPreset = v;
    if (v !== '__custom__') {
      exportProfileSession()?.selectPreset(v==='__default__'?{}:(state.export.presets[v]||state.export.custom[v]||{}));
      state.export.options = exportPresetOptions(v);
      renderExportSections();
    }
    renderExportPresetCards();
  };
  renderExportPresetCards();
}

/* Visual preset gallery: one card per preset with its signature colours, so a
   style can be picked by look instead of by name. Mirrors #exp-preset. */
function renderExportPresetCards() {
  const host = $('exp-preset-cards');
  const sel = $('exp-preset');
  if (!host || !sel || !state.export.defaults) return;
  const focused = host.contains(document.activeElement) ? document.activeElement.dataset.preset : null;
  host.replaceChildren();
  const catalog = new Map((state.export.catalog || []).map(profile => [profile.id, profile]));
  [...sel.options].forEach(o => {
    const v = o.value;
    if (v === '__custom__' && sel.value !== '__custom__') return;
    if (v === '__default__' && state.export.fmt === 'pptx' && sel.value !== v) return;
    const opts = exportPresetOptions(v);
    const card = document.createElement('button');
    card.type = 'button';
    card.className = 'exp-preset-card';
    card.dataset.preset = v;
    card.title = o.text;
    card.setAttribute('aria-pressed', String(sel.value === v));
    const swatch = document.createElement('span');
    swatch.className = 'exp-preset-swatch';
    swatch.setAttribute('aria-hidden', 'true');
    const profile = catalog.get(v);
    const colors = profile?.previewColors || ['#ffffff', opts.headings?.h1?.color, opts.link?.color];
    ['paper', 'ink', 'accent'].forEach((part, index) => {
      const color = colors[index];
      if (typeof color === 'string' && /^#[\da-f]{6}$/i.test(color)) swatch.style.setProperty('--preset-' + part, color);
    });
    swatch.dataset.previewFormat = state.export.fmt;
    if (profile?.cover && profile.id === 'pptx-' + profile.cover && /^[a-z]+$/.test(profile.cover)) {
      const cover = document.createElement('img');
      cover.src = '/assets/data/slide-covers/' + profile.cover + '.jpg';
      cover.alt = '';
      swatch.classList.add('exp-template-cover');
      swatch.append(cover);
    } else {
      for (let i = 0; i < 3; i++) swatch.appendChild(document.createElement('i'));
    }
    const name = document.createElement('span');
    name.className = 'exp-preset-name';
    name.textContent = o.text;
    card.append(swatch, name);
    card.addEventListener('click', () => { sel.value = v; sel.onchange(); });
    host.appendChild(card);
  });
  if (focused) [...host.children].find(card => card.dataset.preset === focused)?.focus({ preventScroll: true });
}


let exportSnapshotCache = null, exportSnapshotPreparing = null, exportInFlight = null;
const exportPreviewSnapshots = new Map();
const EXPORT_PREVIEW_CACHE_BYTES = 16 * 1024 * 1024;
async function discardPreparedExports() {
  const snapshots = new Set([...exportPreviewSnapshots.values(), exportSnapshotCache]);
  exportPreviewSnapshots.clear(); exportSnapshotCache = null;
  await Promise.all([...snapshots].map(discardPreparedExport));
}
async function parkPreparedExport(frozen) {
  if (!frozen || frozen.phase !== 'prepared') return;
  const retained = value => value.retained_bytes + (value.previewDataBytes || 0);
  if (!Number.isSafeInteger(frozen.retained_bytes) || retained(frozen) > EXPORT_PREVIEW_CACHE_BYTES) { await discardPreparedExport(frozen); return; }
  exportPreviewSnapshots.set(frozen.key, frozen);
  const bytes = () => [...exportPreviewSnapshots.values()].reduce((sum, value) => sum + retained(value), 0);
  while (exportPreviewSnapshots.size > 5 || bytes() > EXPORT_PREVIEW_CACHE_BYTES) {
    const oldest = exportPreviewSnapshots.values().next().value;
    exportPreviewSnapshots.delete(oldest.key); await discardPreparedExport(oldest);
  }
}
const SNAPSHOT_EXPORT_FORMATS = new Set(['html', 'pdf', 'docx', 'epub', 'tex', 'presentation', 'pptx', 'png', 'png-pages']);
const imageExport = format => format === 'png' || format === 'png-pages';
function exportSnapshotFailure(code) { const error = new Error(code); error.code = code; return error; }
function exportSnapshotId() { return 'export-' + (window.crypto?.randomUUID?.() || crypto.randomUUID()); }
function usesExportSnapshot(fmt, tab) {
  return SNAPSHOT_EXPORT_FORMATS.has(fmt) && (window.READMD_ENGINE === 'rust' || Boolean(window.ReadMDReview?.snapshot(tab)));
}
async function oversizedUntrackedExport(fmt, tab, content) {
  if (window.READMD_ENGINE !== 'rust' || !SNAPSHOT_EXPORT_FORMATS.has(fmt) || new TextEncoder().encode(window.ReadMDReview?.lf(content) ?? content).byteLength <= 4 * 1024 * 1024) return null;
  if (imageExport(fmt) || ['presentation', 'pptx'].includes(fmt)) throw exportSnapshotFailure('review_budget');
  if (!tab || tab.reviewSession || window.ReadMDReview?.snapshot(tab) || window.ReadMDAiHarness?.hasTask(tab)) throw exportSnapshotFailure('review_budget');
  const path = tab.path || tab.reviewPath || ('draft:' + tab.id);
  // This read does not create a review database. Only an explicit absence can
  // permit the compatibility route for an oversized, untracked document.
  const response = await apiFetch('/api/review', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ action: 'resume', path }) });
  const data = await response.json();
  if (!response.ok || data.ok === false || data.error || data.error_code) throw exportSnapshotFailure(data.error_code || 'review_persistence_failed');
  if (data.found !== false || tab.reviewSession || window.ReadMDReview?.snapshot(tab) || window.ReadMDAiHarness?.hasTask(tab)) throw exportSnapshotFailure('review_budget');
  return { source_path: path, source_identity: { tab_id: tab.id, path, edit_generation: tab.editGeneration || 0 } };
}
async function exportSnapshotRequest(action, payload = {}) {
  const response = await apiFetch('/api/export/snapshot', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ action, ...payload }) });
  const data = await response.json();
  if (!response.ok || data.ok === false || data.error_code || data.error) throw exportSnapshotFailure(data.error_code || 'export_failed');
  return data;
}
async function discardPreparedExport(frozen) {
  // Once commit has been sent, only status/reconcile may decide its outcome.
  if (!frozen || !['prepared', 'reserved'].includes(frozen.phase)) return;
  frozen.phase = 'discarded';
  exportPreviewSnapshots.delete(frozen.key); frozen.previewData = null; frozen.previewDataBytes = 0;
  frozen.figuresAborter?.abort();
  if (exportSnapshotCache === frozen) exportSnapshotCache = null;
  try { await exportSnapshotRequest('discard', { snapshot_id: frozen.snapshot_id, call_id: exportSnapshotId() }); } catch (_) {}
}
async function prepareReviewExport(fmt, options, suggestedName, tab, preview = false) {
  if (!tab || !window.ReadMDReview) throw exportSnapshotFailure('review_persistence_failed');
  const stamp = await window.ReadMDReview.capture(tab);
  if (!stamp) throw exportSnapshotFailure('review_persistence_failed');
  const key = JSON.stringify([stamp.document_id, stamp.generation, stamp.review_revision, fmt, options, suggestedName]);
  let frozen = exportSnapshotCache?.key === key ? exportSnapshotCache : exportPreviewSnapshots.get(key);
  if (frozen?.phase === 'prepared') {
    exportPreviewSnapshots.delete(key);
    if (exportSnapshotCache !== frozen) await parkPreparedExport(exportSnapshotCache);
    exportSnapshotCache = frozen;
  }
  if (!frozen || frozen.key !== key || frozen.phase !== 'prepared') {
    await parkPreparedExport(exportSnapshotCache);
    if (exportSnapshotPreparing?.key !== key) {
      const epoch = exportOpenEpoch;
      const work = (async () => {
        const prepare = () => exportSnapshotRequest('prepare', { doc_id: stamp.document_id, generation: stamp.generation,
          review_revision: stamp.review_revision, format: fmt, options, suggestedName, call_id: exportSnapshotId() });
        let prepared;
        try { prepared = await prepare(); }
        catch (error) {
          if (error.code !== 'export_snapshot_budget' || !exportPreviewSnapshots.size) throw error;
          // Release only this modal's parked, uncommitted previews. Review
          // baselines and unfinished output intents are owned by Rust.
          const parked = [...exportPreviewSnapshots.values()]; exportPreviewSnapshots.clear();
          await Promise.all(parked.filter(value => value.phase === 'prepared').map(discardPreparedExport));
          prepared = await prepare();
        }
        if (!prepared.snapshot_id || !Number.isInteger(prepared.pending_count) || !Array.isArray(prepared.pending_ids)) throw exportSnapshotFailure('review_persistence_failed');
        const next = { ...prepared, key, tab, stamp, content: prepared.content ?? stamp.content, options: prepared.options || options,
          phase: 'prepared', commitCallId: exportSnapshotId() };
        if (epoch !== exportOpenEpoch) { await discardPreparedExport(next); throw exportSnapshotFailure('cancelled'); }
        if (exportSnapshotPreparing?.work === work) exportSnapshotCache = next;
        else await parkPreparedExport(next);
        return next;
      })();
      exportSnapshotPreparing = { key, work };
      work.finally(() => { if (exportSnapshotPreparing?.work === work) exportSnapshotPreparing = null; }).catch(() => {});
    }
    frozen = await exportSnapshotPreparing.work;
  }
  if (!preview) {
    exportPreviewSnapshots.delete(frozen.key);
    frozen.phase = 'reserved';
    if (exportSnapshotCache === frozen) exportSnapshotCache = null;
  }
  return frozen;
}
async function bindSnapshotRuntime(frozen) {
  // Preparation already owns the body and resource bytes. Installation can
  // fill only missing runtime identities on that same prepared snapshot.
  if (frozen.runtime_ready === true) return;
  const runtime = await exportSnapshotRequest('runtime', { snapshot_id: frozen.snapshot_id });
  if (runtime.runtime_ready !== true) throw exportSnapshotFailure('export_snapshot_runtime_unavailable');
  frozen.runtime_ready = true;
}
function snapshotPublicationOptions(frozen, options) {
  const projection = frozen?.engine_identity?.projection?.engine;
  return { ...options, pdf: { ...(options.pdf || {}), engine: ['rust', 'typst'].includes(projection) ? projection : 'rust' } };
}
async function prepareSnapshotFigures(frozen) {
  if (!frozen.figuresPromise) frozen.figuresPromise = (async () => {
    // The authoritative body and file bytes already belong to the snapshot.
    // Browser-rendered SVGs are bound once to that snapshot's exact fence keys.
    // Cancelling a preview must not abort the same prepared SVG work after an
    // export has reserved it. Discard owns this snapshot's resource lifetime.
    frozen.figuresAborter = new AbortController();
    const renderedOptions = await prepareExportFigures(frozen.content, frozen.options, frozen.figuresAborter.signal);
    if (renderedOptions.figures?.rendered?.length) {
      const bound = await exportSnapshotRequest('figures', {
        snapshot_id: frozen.snapshot_id, rendered: renderedOptions.figures.rendered, call_id: exportSnapshotId() });
      frozen.runtime_ready = bound.runtime_ready === true;
      if (Number.isSafeInteger(bound.retained_bytes)) frozen.retained_bytes = bound.retained_bytes;
    }
    return renderedOptions;
  })().catch(error => { frozen.figuresPromise = null; throw error; });
  return frozen.figuresPromise;
}
async function viewExportChanges(tab) {
  closeExportModal();
  if (!tab || !state.tabs?.includes(tab)) return;
  if (typeof getActiveTab === 'function' && getActiveTab() !== tab && typeof switchTab === 'function') await switchTab(tab.id);
  if (typeof getActiveTab === 'function' && getActiveTab() !== tab) return;
  if (!state.editing && typeof toggleEdit === 'function') await toggleEdit();
  window.ReadMDReview?.navigate(1, tab);
}
async function confirmReviewExport(frozen, allowPending = true) {
  if (!frozen.pending_count) return true;
  const choice = await askChoice(i18n.t('export.reviewTitle'), allowPending ? i18n.t('export.reviewDescription', { count: frozen.pending_count }) : i18n.t('export.reviewRequired'), [
    ...(allowPending ? [{ id: 'export', label: i18n.t('export.acceptAllAndExport'), kind: 'accent' }] : []),
    { id: 'review', label: i18n.t('export.viewChanges') },
    { id: 'cancel', label: i18n.t('dialog.cancel') },
  ]);
  if (choice === 'export' && allowPending) { frozen.acceptPending = true; return true; }
  await discardPreparedExport(frozen);
  if (choice === 'review') await viewExportChanges(frozen.tab);
  return false;
}
async function commitReviewExport(frozen, taskId) {
  frozen.phase = 'committing';
  const payload = { snapshot_id: frozen.snapshot_id, call_id: frozen.commitCallId, task_id: taskId || exportSnapshotId(), accept_pending: Boolean(frozen.acceptPending) };
  let result;
  try { result = await exportSnapshotRequest('commit', payload); }
  catch (error) {
    // The writer may already have committed despite a lost acknowledgement.
    // Reconciliation never starts another export or broadens review consent.
    if (!error.code) {
      try { result = await exportSnapshotRequest('reconcile', { snapshot_id: frozen.snapshot_id, call_id: frozen.commitCallId }); } catch (_) {}
    }
    if (!result) return { ok: false, error_code: error.code || 'export_failed' };
  }
  if (result.receipt) result = result.receipt;
  if (result.ok !== true || typeof result.path !== 'string' || !result.path) return { ok: false, error_code: result.error_code || 'export_failed' };
  frozen.phase = 'complete';
  if (result.ok !== false && window.ReadMDReview) {
    if (result.review) await window.ReadMDReview.adopt(result.review, frozen.tab);
    else if (result.finalization_pending) await window.ReadMDReview.adopt(null, frozen.tab, frozen.stamp.document_id);
  }
  return result;
}

// Only the trusted frozen writer produces this ZIP32 profile. Native hosts
// verify the sealed transfer and destination bytes; no mobile ZIP extraction.
function mobileEpubSignature(bytes) {
  if (bytes.length < 80) return false;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const u16 = at => view.getUint16(at, true), u32 = at => view.getUint32(at, true);
  const end = bytes.length - 22;
  if (u32(0) !== 0x04034b50 || (u16(6) & ~0x800) || u16(8) !== 0 || u32(18) !== 20 || u32(22) !== 20
      || u16(26) !== 8 || u16(28) !== 0
      || String.fromCharCode(...bytes.subarray(30, 58)) !== 'mimetypeapplication/epub+zip'
      || u32(end) !== 0x06054b50 || u16(end + 4) || u16(end + 6) || u16(end + 20)
      || u16(end + 10) < 3 || u16(end + 8) !== u16(end + 10)) return false;
  const directory = u32(end + 16), size = u32(end + 12);
  return directory >= 58 && directory + size === end && directory + 46 <= end && u32(directory) === 0x02014b50;
}

async function exportMobileCopy(frozen, suggestedName, taskId, task, epoch, format) {
  try {
    const current = () => epoch === exportOpenEpoch && state.export.fmt === format;
    if (!current()) return { ok: false, canceled: true };
    if (!['pdf', 'html', 'epub', 'docx', 'pptx'].includes(format) || frozen.format !== format || frozen.pending_count !== 0 || frozen.pending_ids.length) throw exportSnapshotFailure('export_snapshot_consent_required');
    if (typeof window.ReadMDNativeSaveDocument !== 'function') throw exportSnapshotFailure('dialog_unavailable');
    let data;
    // Every format requires a frozen, non-committing artifact receipt. A PDF
    // page preview and a native readback alone cannot prove its snapshot identity.
    try { data = await exportSnapshotRequest('artifact', { snapshot_id: frozen.snapshot_id, ...(taskId ? { task_id: taskId } : {}) }); }
    catch (error) { if (error.code === 'cancelled') return { ok: false, canceled: true }; throw error; }
    if (data.canceled === true) return { ok: false, canceled: true };
    const limit = 32 * 1024 * 1024;
    const encoded = data.bytes_base64, mime = { pdf: 'application/pdf', html: 'text/html;charset=utf-8', epub: 'application/epub+zip', docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', pptx: 'application/vnd.openxmlformats-officedocument.presentationml.presentation' }[format];
    if (data.ok !== true || data.format !== format || typeof encoded !== 'string' || !encoded.length
        || typeof data.snapshot_id !== 'string' || !data.snapshot_id || data.snapshot_id !== frozen.snapshot_id || data.encoding !== 'base64' || data.mime !== mime
        || data.exported_copy !== true || data.artifact_only !== true || !Number.isSafeInteger(data.size) || data.size < 1
        || !/^[a-f0-9]{64}$/.test(data.sha256 || '')
        || format === 'pdf' && (data.mode !== 'artifact' || !Number.isSafeInteger(data.pages) || data.pages < 1)
        || ['epub', 'docx', 'pptx'].includes(format) && data.mode !== 'artifact') throw exportSnapshotFailure('export_snapshot_output_unverified');
    if (data.size > limit) throw exportSnapshotFailure('review_budget');
    if (encoded.length > Math.ceil(limit / 3) * 4) throw exportSnapshotFailure('review_budget');
    if (encoded.length % 4 || /[^A-Za-z0-9+/=]/.test(encoded)) throw exportSnapshotFailure('export_snapshot_output_unverified');
    let binary;
    try { binary = atob(encoded); } catch (_) { throw exportSnapshotFailure('export_snapshot_output_unverified'); }
    if (binary.length > limit) throw exportSnapshotFailure('review_budget');
    if (format === 'pdf' && !binary.startsWith('%PDF-')) throw exportSnapshotFailure('export_snapshot_output_unverified');
    const bytes = Uint8Array.from(binary, value => value.charCodeAt(0));
    if (format === 'epub' && !mobileEpubSignature(bytes)) throw exportSnapshotFailure('export_snapshot_output_unverified');
    if (['docx', 'pptx'].includes(format)) {
      const end = bytes.length - 22;
      if (end < 4 || bytes[0] !== 80 || bytes[1] !== 75 || bytes[2] !== 3 || bytes[3] !== 4 ||
          bytes[end] !== 80 || bytes[end + 1] !== 75 || bytes[end + 2] !== 5 || bytes[end + 3] !== 6) throw exportSnapshotFailure('export_snapshot_output_unverified');
    }
    if (bytes.length !== data.size || !window.crypto?.subtle?.digest) throw exportSnapshotFailure('export_snapshot_output_unverified');
    const hash = [...new Uint8Array(await window.crypto.subtle.digest('SHA-256', bytes))].map(value => value.toString(16).padStart(2, '0')).join('');
    if (hash !== data.sha256) throw exportSnapshotFailure('export_snapshot_output_unverified');
    const blob = new Blob([bytes], { type: mime });
    // Keep the current draft durable even if choosing a destination suspends or
    // terminates the app. Exporting a copy never clears this recovery record.
    if (!await window.ReadMDRecovery?.flush()) throw exportSnapshotFailure('review_persistence_failed');
    if (!current() || task?.isCancelled?.()) return { ok: false, canceled: true };
    const stem = String(suggestedName || 'document').replace(/[\\/:*?"<>|\u0000-\u001f\u007f]/g, '_')
      .replace(/^\.+/, '').trim().slice(0, 175).replace(/[\uD800-\uDBFF]$/, '') || 'document';
    // Rendering has finished; cancellation now belongs to the system picker.
    $('export-cancel')?.classList.add('hidden');
    const outcome = await window.ReadMDNativeSaveDocument(blob, stem + '.' + format);
    if (outcome?.canceled === true) return { ok: false, canceled: true };
    if (outcome?.saved !== true || outcome.exportedCopy !== true) throw exportSnapshotFailure('export_snapshot_output_unverified');
    return { ok: true, exportedCopy: true, size: blob.size,
      warns: Array.isArray(data.warnings) ? data.warnings.filter(value => typeof value === 'string') : [],
      warn_items: Array.isArray(data.warn_items) ? data.warn_items.filter(value => value && typeof value.code === 'string') : undefined };
  } finally {
    // No commit intent was sent: releasing these owned inputs cannot accept
    // review changes, update the source file, or discard the editor's draft.
    await discardPreparedExport(frozen);
  }
}

/* Single flight: a double click (or Enter + click) never sends two exports. */
function runExport() {
  if (exportInFlight) return exportInFlight;
  if (!validateEpubNumericControls(true)) return false;
  if(window.ReadMDPublication?.lineSpacing.validateExport($('export-opts'),true)===false||window.ReadMDPublication?.tracking.validateExport($('export-opts'),true)===false||window.ReadMDPublication?.baseline.validateExport($('export-opts'),true)===false)return false;
  if (!window.ReadMDTask) {
    exportInFlight = Promise.resolve(runExportOnce()).finally(() => { exportInFlight = null; });
    return exportInFlight;
  }
  if (window.ReadMDTask.isRunning('export')) return;
  cancelNativeExportPreview();
  const res = $('export-result');
  if (res) { res.className = 'export-result'; res.title = ''; }
  $('export-open')?.classList.add('hidden');
  $('export-reveal')?.classList.add('hidden');
  renderExportWarns([]);
  // EPUB and the browser-only presentation preview have their own routes and
  // are not cancellable; everything through /api/export is.
  const cancellable = state.export.fmt !== 'epub' || usesExportSnapshot(state.export.fmt, typeof getActiveTab === 'function' ? getActiveTab() : null);
  const taskId = cancellable ? window.ReadMDTask.newTaskId('export') : '';
  exportInFlight = Promise.resolve(window.ReadMDTask.run('export', task => runExportOnce(taskId, task), {
    trigger: ['export-run'],
    status: res,
    label: (window.i18n ? window.i18n.t('task.exporting') : '') || '',
    cancel: cancellable ? { id: taskId, button: 'export-cancel' } : null,
  })).finally(() => { exportInFlight = null; });
  return exportInFlight;
}

async function runExportOnce(taskId, task = null) {
  const fmt = state.export.fmt;
  if (window.READMD_MOBILE === true && !['pdf', 'html', 'epub', 'docx', 'pptx'].includes(fmt)) {
    const message = i18n.t('export.mobileFormatUnavailable');
    const result = $('export-result');
    if (result) { result.textContent = message; result.className = 'export-result err'; result.title = message; }
    showToast(message);
    return false;
  }
  if (!validateEpubNumericControls(true)) return false;
  if(window.ReadMDPublication?.lineSpacing.validateExport($('export-opts'),true)===false||window.ReadMDPublication?.tracking.validateExport($('export-opts'),true)===false||window.ReadMDPublication?.baseline.validateExport($('export-opts'),true)===false)return false;
  const mobileCopy = ['pdf', 'html', 'epub', 'docx', 'pptx'].includes(fmt) && window.READMD_MOBILE === true;
  const nativePublicationCopy = fmt === 'docx' || mobileCopy && fmt === 'pptx';
  const mobileEpoch = exportOpenEpoch;
  const mobileCurrent = () => mobileEpoch === exportOpenEpoch && state.export.fmt === fmt;
  const layoutFormat = imageExport(fmt) ? 'pdf' : fmt;
  const rememberedOptions = collectExportOptions();
  let options = effectiveExportOptions(rememberedOptions);
  if (fmt === 'epub' && expEpubNumericIssue(options)) { showToast(i18n.t('error.epub_invalid_options')); return false; }
  const spacingError=window.ReadMDPublication?.lineSpacing.issue(options,fmt,options.pdf?.engine)||window.ReadMDPublication?.tracking.issue(options,fmt)||window.ReadMDPublication?.baseline.issue(options,fmt,options.pdf?.engine);if(spacingError){showToast(i18n.t(spacingError));return false;}
  let content = currentExportContent();
  if(!exportProfileIsCurrent(content)){showToast(i18n.t('export.inputsChanged'));return false;}
  const baseDir = state.dir || '';
  const suggestedName = currentExportName();
  const preset = ($('exp-preset') || {}).value || '__custom__';
  const originTab = typeof getActiveTab === 'function' ? getActiveTab() : null;
  let frozen = null, legacyIdentity = null;
  try {
    if (mobileCopy && typeof window.ReadMDNativeSaveDocument !== 'function') throw exportSnapshotFailure('dialog_unavailable');
    legacyIdentity = mobileCopy ? null : await oversizedUntrackedExport(fmt, originTab, content);
    if (!legacyIdentity && usesExportSnapshot(fmt, originTab)) {
      // Flush and freeze before confirmation, capability installation, image
      // work or the native chooser. Everything after this uses this identity.
      frozen = await prepareReviewExport(fmt, options, suggestedName, originTab);
      content = frozen.content;
      options = frozen.options;
      if (!await confirmReviewExport(frozen, !mobileCopy)) return false;
    } else if (originTab && window.ReadMDReview) {
      if (!await window.ReadMDReview.flush(originTab)) return false;
      const mark = window.ReadMDReview.snapshot(originTab);
      if (mark?.changes.some(change => change.decision === 'pending' || change.conflict || change.decision === 'conflict')) {
        const action = await askChoice(i18n.t('export.reviewTitle'), i18n.t('export.reviewRequired'), [
          { id: 'review', label: i18n.t('export.viewChanges'), kind: 'accent' }, { id: 'cancel', label: i18n.t('dialog.cancel') },
        ]);
        if (action === 'review') await viewExportChanges(originTab);
        return false;
      }
    }
  } catch (error) {
    await discardPreparedExport(frozen);
    showToast(apiMessage({ error_code: error.code || 'export_failed' }, 'toast.unknownError'));
    return false;
  }
  const engineCapability={typst:'typst',xelatex:'latex',pdflatex:'latex'}[options.pdf?.engine];
  if(layoutFormat==='pdf'&&engineCapability){
    const epoch=exportOpenEpoch;
    if(!await window.ReadMDCapabilities.ensure(engineCapability)||epoch!==exportOpenEpoch){await discardPreparedExport(frozen);return false;}
  }
  if((layoutFormat==='pdf'||(nativePublicationCopy&&frozen))&&!await ReadMDCapabilities.ensurePublication(content,nativePublicationCopy?snapshotPublicationOptions(frozen,options):options,layoutFormat)){await discardPreparedExport(frozen);return false;}
  busy(true);
  let r = null;
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const failedResult = reason => {
    const failed = $('export-result');
    if (failed) { failed.textContent = _t('toast.exportFailed') + reason; failed.className = 'export-result err'; failed.title = reason; }
    showToast(_t('toast.exportFailed') + reason);
  };

  try {
    if (frozen) {
      await bindSnapshotRuntime(frozen);
      options = await prepareSnapshotFigures(frozen);
      // Rendered labels can introduce CJK glyphs absent from the diagram
      // source. Install against the frozen SVGs, then bind missing fonts on
      // this same snapshot before committing its output.
      if ((layoutFormat === 'pdf' || nativePublicationCopy) && !await ReadMDCapabilities.ensurePublication(content, nativePublicationCopy ? snapshotPublicationOptions(frozen, options) : options, layoutFormat)) {
        await discardPreparedExport(frozen); busy(false); return false;
      }
      await bindSnapshotRuntime(frozen);
      r = mobileCopy ? await exportMobileCopy(frozen, suggestedName, taskId, task, mobileEpoch, fmt) : await commitReviewExport(frozen, taskId);
    } else {
    options=await prepareExportFigures(content,options);
    if (fmt === 'epub') {
      const epubOpts = options.epub || options.meta || {};
      const epubPayload = {
        title: epubOpts.title || '',
        author: epubOpts.author || '',
        publisher: epubOpts.publisher || '',
        isbn: epubOpts.isbn || '',
        splitLevel: epubOpts.splitLevel || 'h1',
        fontSize: epubOpts.fontSize,
        lineHeight: epubOpts.lineHeight,
        marginV: epubOpts.marginV,
        marginH: epubOpts.marginH,
        ...epubOpts
      };
      // Automatic language stays absent; source/common metadata resolves it.
      // Keep the backend's legacy fallback for documents without a declaration.
      const fullPayload = { ...options, epub: epubPayload };
      if (hasPy && py.export_epub) {
        r = await py.export_epub(content, '', epubPayload, fullPayload, baseDir, legacyIdentity || undefined);
      } else {
        const resp = await apiFetch('/api/export/epub', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ content: content, meta: epubPayload, epub: epubPayload, options: fullPayload, baseDir: baseDir, confirm: true, ...legacyIdentity })
        });
        r = await resp.json();
      }
    } else if (fmt === 'presentation' && !(window.READMD_ENGINE === 'rust' || (hasPy && py && typeof py.export_doc === 'function'))) {
      // Browser-only fallback: the in-app preview endpoint returns the HTML.
      const resp = await apiFetch('/api/export/presentation', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ content: content, theme: options.theme || 'black', transition: options.transition || 'slide' })
      });
      r = await resp.json();
    } else {
      const payload = {
        content: content,
        baseDir: baseDir,
        suggestedName: suggestedName,
        options: options,
        ...legacyIdentity,
      };
      if (taskId) payload.task_id = taskId;
      if (hasPy && py && typeof py.export_doc === 'function') {
        r = await py.export_doc(fmt, payload);
      } else {
        const resp = await apiFetch('/api/export', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(Object.assign({ format: fmt }, payload))
        });
        r = await resp.json();
      }
    }
    }
  } catch (e) {
    await discardPreparedExport(frozen);
    if (mobileCopy && !mobileCurrent()) { busy(false); return false; }
    failedResult(apiMessage({ error_code: e.code || 'export_failed' }, 'toast.unknownError'));
    busy(false);
    return;
  }
  busy(false);
  if (mobileCopy && !mobileCurrent()) {
    if (r?.ok && r.exportedCopy) showToast(_t('toast.exportSuccess') + ' · ' + _t('storage.draftKept'));
    return false;
  }
  if (!r) { failedResult(_t('toast.unknownError')); return; }
  if ((!r.ok && r.error_code === 'cancelled') || (r.canceled && !r.error_code)) {
    const res = $('export-result');
    if (res) { res.textContent = _t('task.cancelled') || ''; res.className = 'export-result'; res.title = ''; }
    return;
  }
  if (!r.ok) {
    const reason = apiMessage(r, 'toast.unknownError') || '';
    failedResult(reason);
    if (r.details) renderExportWarns([r.details]);
    return;
  }
  const res = $('export-result');
  res.textContent = r.exportedCopy ? _t('toast.exportSuccess') + ' · ' + _t('storage.draftKept')
    : (_t('toast.exportedPrefix') || '') + (r.path || _t('toast.exportSuccess') || '');
  res.className = 'export-result ok';
  const warnList = warnMessages(r);
  if (r.finalization_pending) warnList.push(_t('export.finalizationPending'));
  else if (r.review_conflicts?.length) warnList.push(_t('review.conflict'));
  if(options.figures?.rendered){options={...options,figures:{...options.figures}};delete options.figures.rendered;}
  state.export.last = { fmt, options:rememberedOptions, preset };
  try {
    if (hasPy && py.save_export_presets && !(await py.save_export_presets({ last: state.export.last }))) throw new Error('preset_save_failed');
  } catch (_) { warnList.push(_t('export.lastPresetSaveFailed')); }
  res.title = warnList.join('\n');
  renderExportWarns(warnList, r);
  if (r.path && hasPy && py) {
    const report = (out) => {
      if (out && out.ok === false) {
        showToast(out.error_code === 'path_not_found'
          ? (_t('toast.pathNotFound') || '文件不存在或已被移动')
          : (_t('toast.openFailed') || '无法打开'));
      }
    };
    $('export-open').classList.remove('hidden');
    $('export-reveal').classList.remove('hidden');
    const openResult = async (id, action) => {
      const button = $(id);
      if (button.disabled) return;
      button.disabled = true;
      try { report(await action(r.path)); }
      catch (_) { showToast(_t('toast.openFailed')); }
      finally { button.disabled = false; }
    };
    $('export-open').onclick = () => openResult('export-open', path => py.open_path(path));
    $('export-reveal').onclick = () => openResult('export-reveal', path => py.reveal_path(path));
  }
  if (warnList.length) showToast(_t('toast.exportCompleteWarns', { count: warnList.length }) || ('导出完成，' + warnList.length + ' 条提示'), 3600);
  else showToast(r.exportedCopy ? _t('toast.exportSuccess') + ' · ' + _t('storage.draftKept') : (_t('toast.exportSuccess') || ''));
}

/* 导出结果下方的可展开警告列表（相同提示合并计数） */
let exportWarningState = {list:[],payload:null};
function renderExportWarns(list, payload = null) {
  exportWarningState={list:[...(list||[])],payload};
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  let box = $('export-warns');
  if (!box) {
    const anchor = $('export-result');
    if (!anchor || !anchor.parentElement) return;
    box = document.createElement('details');
    box.id = 'export-warns';
    box.className = 'export-warns';
    anchor.parentElement.insertAdjacentElement('afterend', box);
  }
  box.innerHTML = '';
  if (!list || !list.length) { box.classList.add('hidden'); return; }
  const counts = new Map();
  list.forEach(w => counts.set(w, (counts.get(w) || 0) + 1));
  const sum = document.createElement('summary');
  sum.textContent = _t('export.warnsTitle', { count: list.length });
  box.appendChild(sum);
  const ul = document.createElement('ul');
  counts.forEach((n, w) => {
    const li = document.createElement('li');
    const coded=String(w).match(/^([a-z][a-z0-9_]*)(?::\s*(.*))?$/su),code=coded?.[1]||w;
    const key='warn.'+code, localized=_t(key), errorKey='error.'+code, errorLocalized=localized&&localized!==key?'':_t(errorKey);
    const translated=localized&&localized!==key?localized:errorLocalized&&errorLocalized!==errorKey?errorLocalized:'';
    const message=translated?translated+(coded?.[2]?' · '+coded[2]:''):w;
    li.textContent = n > 1 ? message + ' ×' + n : message;
    ul.appendChild(li);
  });
  box.appendChild(ul);
  box.classList.remove('hidden');
}

window.addEventListener('readmd:language-changed',()=>{
  if($('export-modal')?.classList.contains('hidden')!==false)return;
  const host=$('export-opts'),scroll=host.scrollTop,open=[...host.querySelectorAll('.exp-sec')].map(e=>e.classList.contains('open'));
  const warning=exportWarningState;
  renderExportPresetSelect();renderExportSections();
  host.querySelectorAll('.exp-sec').forEach((e,i)=>e.classList.toggle('open',!!open[i]));host.scrollTop=scroll;
  renderExportWarns(warning.payload?warnMessages(warning.payload):warning.list,warning.payload);
});

function importExportPresetPack() {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = '.json,application/json';
  input.addEventListener('change', async () => {
    const file = input.files?.[0];
    if (!file) return;
    if (file.size > 256 * 1024) { showToast(i18n.t('plugin.installFailed')); return; }
    try {
      const pack = JSON.parse(await file.text());
      const response = await apiFetch('/api/export/presets', {
        method: 'POST', headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ install_pack: pack }),
      });
      const data = await response.json();
      if (!response.ok || data.ok !== true) {
        showToast(apiMessage(data, 'plugin.installFailed'));
        return;
      }
      state.export.ready = false;
      showToast(i18n.t('plugin.installed'));
    } catch {
      showToast(i18n.t('plugin.installFailed'));
    }
  }, { once: true });
  input.click();
}

async function expSavePreset() {
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  const box = $('exp-save-name');
  box.classList.remove('hidden');
  const input = $('exp-save-input');
  input.value = '';
  input.focus();
  $('exp-save-ok').onclick = async () => {
    const button = $('exp-save-ok');
    if (button.disabled) return;
    const name = input.value.trim();
    if (!name) { showToast(_t('toast.enterPresetName') || ''); return; }
    const presetNames = getExportPresetNames();
    if (name === '__default__' || name === '__custom__' || presetNames[name] || (state.export.presets && state.export.presets[name])) {
      showToast(_t('toast.presetNameConflict') || '');
      return;
    }
    if(window.ReadMDPublication?.lineSpacing.validateExport($('export-opts'),true)===false||window.ReadMDPublication?.tracking.validateExport($('export-opts'),true)===false||window.ReadMDPublication?.baseline.validateExport($('export-opts'),true)===false)return;
    if (!validateEpubNumericControls(true)) return;
    const options = collectExportOptions();
    if (expEpubNumericIssue(options)) { showToast(_t('error.epub_invalid_options')); return; }
    const custom = Object.assign({}, state.export.custom, { [name]: { ...options, presetFormat: state.export.fmt } });
    const last = { fmt: state.export.fmt, options, preset: name };
    button.disabled = true;
    try {
      const patch = { custom, last };
      if (hasPy && py && typeof py.save_export_presets === 'function') {
        if (!(await py.save_export_presets(patch))) throw new Error(_t('export.presetSaveFailed'));
      } else {
        const response = await apiFetch('/api/export/presets', {
          method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(patch),
        });
        const data = await response.json();
        if (!response.ok || !data.ok) throw new Error(_t('export.presetSaveFailed'));
      }
      state.export.custom = custom;
      state.export.last = last;
      state.export.options = options;
      state.export.selectedPreset = name;
      renderExportPresetSelect();
      updateExportLivePreview();
      box.classList.add('hidden');
      showToast(_t('toast.presetSaved', { name }) || ('预设已保存：' + name));
    } catch (e) {
      $('export-result').textContent = _t('export.presetSaveFailed');
      $('export-result').className = 'export-result err';
      showToast(_t('export.presetSaveFailed'));
    } finally { button.disabled = false; }
  };
  $('exp-save-cancel').onclick = () => box.classList.add('hidden');
}

/* ---------------- AI 风格排版设计师 ---------------- */

function initExportAiDesigner() {
  const genBtn = $('exp-ai-gen-btn');
  const promptInput = $('exp-ai-prompt');
  if (genBtn && promptInput) {
    genBtn.onclick = () => generateExportStyleWithAi(promptInput.value.trim());
    promptInput.onkeydown = e => {
      if (e.key === 'Enter') {
        e.preventDefault();
        generateExportStyleWithAi(promptInput.value.trim());
      }
    };
  }
}

async function generateExportStyleWithAi(stylePrompt) {
  const genButton = $('exp-ai-gen-btn');
  if (genButton?.disabled) return;
  const _t = (k, p) => window.i18n ? window.i18n.t(k, p) : k;
  if (!stylePrompt) {
    showToast(_t('exportai.placeholder') || '');
    return;
  }
  if (genButton) genButton.disabled = true;
  const statusEl = $('exp-ai-status');
  if (statusEl) {
    statusEl.classList.remove('hidden');
    statusEl.textContent = _t('exportai.generating') || '';
  }

  try {
    const connection = typeof ensureAiConfigured === 'function'
      ? await ensureAiConfigured()
      : (typeof resolveSharedAiConnection === 'function' ? await resolveSharedAiConnection() : null);
    if (!connection) {
      if (statusEl) statusEl.textContent = _t('toast.noApiKeyNotice');
      return;
    }
    const res = await apiFetch('/api/ai/chat', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        provider: connection.provider,
        credential_id: connection.credential_id,
        model: connection.model,
        base_url: connection.base_url,
        mode: connection.mode,
        endpoint_mode: connection.endpoint_mode,
        headers: connection.headers,
        skill_id: 'readmd-export-style',
        skill_variables: {
          request: stylePrompt,
          context: '',
          document: stylePrompt,
          language: (window.i18n && window.i18n.locale) || document.documentElement.lang || 'en',
          output_format: 'JSON'
        },
        messages: [{ role: 'user', content: stylePrompt }],
        stream: false
      })
    });

    if (!res.ok) {
      const errText = await res.text().catch(() => '');
      let errMsg = 'HTTP ' + res.status;
      try {
        const errJson = JSON.parse(errText);
        if (errJson.error) errMsg = errJson.error;
      } catch (e) {
        if (errText) errMsg = errText.slice(0, 100);
      }
      throw new Error(errMsg);
    }

    let text = '';
    const contentType = res.headers.get('content-type') || '';
    if (contentType.includes('application/json')) {
      const data = await res.json();
      text = data.content || (data.choices && data.choices[0] && data.choices[0].message && data.choices[0].message.content) || '';
    } else {
      const rawText = await res.text();
      const lines = rawText.split('\n');
      const chunks = [];
      for (const line of lines) {
        if (line.startsWith('data:')) {
          const jsonStr = line.slice(5).trim();
          if (jsonStr && jsonStr !== '[DONE]') {
            try {
              const d = JSON.parse(jsonStr);
              if (d.type === 'delta' && d.delta) chunks.push(d.delta);
              else if (d.d) chunks.push(d.d);
              else if (d.content) chunks.push(d.content);
            } catch (e) {}
          }
        }
      }
      text = chunks.length ? chunks.join('') : rawText;
    }

    text = text.replace(/^```json\s*/i, '').replace(/^```\s*/, '').replace(/\s*```$/, '').trim();
    const parsed = normalizeExportAiPayload(JSON.parse(text));

    // Apply options to export state and DOM
    state.export.options = expDeepMerge(state.export.options || state.export.defaults, parsed);
    const presetSelect = $('exp-preset');
    if (presetSelect) presetSelect.value = '__custom__';
    state.export.selectedPreset = '__custom__';
    applyExportOptionsToDom();
    updateExportLivePreview();

    if (statusEl) {
      statusEl.textContent = _t('exportai.applied') || '';
      setTimeout(() => statusEl.classList.add('hidden'), 3000);
    }
    showToast(_t('exportai.applied') || '');
  } catch (e) {
    if (statusEl) {
      statusEl.textContent = (_t('ai.reqFailMsg') || '') + e.message;
    }
    showToast((_t('toast.unknownError') || '') + e.message);
  } finally {
    if (genButton) genButton.disabled = false;
  }
}

function exportPaperSize(page) {
  const dimensions = {A3:[297,420],A4:[210,297],A5:[148,210],B5:[176,250],Letter:[215.9,279.4],Legal:[215.9,355.6]};
  const pair = page.size === 'Custom' ? [Number(page.width)||210,Number(page.height)||297] : dimensions[page.size] || dimensions.A4;
  return page.orientation === 'landscape' ? [Math.max(...pair),Math.min(...pair)] : pair;
}
