'use strict';

/* The reader owns the popover, never the article DOM. Nothing from this
   surface participates in normal document copy, print or export. */
(() => {
  const enabled = document.getElementById('ai-reading-enabled');
  if (!enabled) return;
  const t = key => i18n.t(key);
  const icons = {
    explain: '<path d="M9 17c0-4-4-4-4-9a7 7 0 0 1 14 0c0 5-4 5-4 9zM10 21h4M12 17v-6m-2-2 2 2 2-2"/>',
    summary: '<path d="M9 5h12M9 12h9M9 19h10M3 5h1m-1 7h1m-1 7h1"/>',
    translate: '<path d="M3 5h10M8 3v2m3 0c-1 5-4 8-8 10m2-7c1 2 3 4 6 5m1 8 4.5-11L21 21m-7-4h5"/>',
    note: '<path d="M12 4H5a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h13a2 2 0 0 0 2-2v-7M9 15l1-4 8-8a2 2 0 0 1 3 3l-8 8Z"/>',
    ask: '<path d="M20 11v5a2 2 0 0 1-2 2H9l-5 3v-3a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h7M17 2l1.4 3.6L22 7l-3.6 1.4L17 12l-1.4-3.6L12 7l3.6-1.4Z"/>',
    send: '<path d="M12 20V4m-7 7 7-7 7 7"/>',
    remove: '<path d="M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7"/>',
    close: '<path d="m6 6 12 12M18 6 6 18"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor"/>',
  };
  const ignored = '[data-rd-chrome],button,input,textarea,select,summary,[contenteditable=true],.rd-fnref,.rd-footnotes,.rd-anchor,.review-block-actions,.code-doc-bar,.code-chunk-head,mjx-assistive-mml,[hidden]';
  const drafts = new WeakMap();
  let active = null, selecting = false, timer;
  const node = (tag, name, text) => {
    const el = document.createElement(tag);
    if (name) el.className = 'rd-select-' + name;
    if (text !== undefined) el.textContent = text;
    return el;
  };
  function button(action, key, run) {
    const el = node('button', action);
    el.type = 'button'; el.dataset.action = action;
    el.setAttribute('aria-label', el.title = t(key));
    const icon = icons[action] || AI_ICONS[action];
    if (icon) el.innerHTML = '<svg viewBox="0 0 24 24" aria-hidden="true">' + icon + '</svg>';
    else el.textContent = t(key);
    el.addEventListener('click', run);
    return el;
  }
  function close() {
    clearTimeout(timer);
    const s = active;
    if (!s) return;
    active = null;
    s.controller?.abort();
    s.size.disconnect(); s.changes.disconnect();
    cancelAnimationFrame(s.frame);
    if (s.box.contains(document.activeElement)) s.root.focus({ preventScroll: true });
    s.box.remove();
    window.CSS?.highlights?.delete('readmd-reading');
  }
  function current(s) {
    const head = window.ReadMDReview?.snapshot(s.tab);
    return active === s && getActiveTab() === s.tab && s.tab.path === s.path && s.tab.revision === s.revision &&
      state.editing === s.editing && s.tab.editGeneration === s.generation && s.tab.inputGeneration === s.input &&
      (!s.head || (head?.document_id === s.head.document_id && head?.generation === s.head.generation)) &&
      isNavigationCurrent(s.navigation) && (!s.editing || window.cmView?.state.doc === s.doc) &&
      s.root.contains(s.start) && s.root.contains(s.end) && !s.range.collapsed && !window.ReadMDModal?.top();
  }
  function place(s) {
    if (!current(s)) { if (active === s) close(); return; }
    const rect = s.root.getBoundingClientRect();
    const bounds = { left: Math.max(8, rect.left + 6), right: Math.min(innerWidth - 8, rect.right - 6),
      top: Math.max(8, rect.top + 6), bottom: Math.min(innerHeight - 8, rect.bottom - 6) };
    const rows = Array.from(s.range.getClientRects()).filter(r => r.width && r.height && r.bottom >= bounds.top && r.top <= bounds.bottom);
    if (!rows.length) {
      if (!s.expanded) close();
      else s.box.hidden = true;
      return;
    }
    s.box.hidden = false;
    const width = bounds.right - bounds.left;
    if (width < 280) { bounds.left = 8; bounds.right = innerWidth - 8; }
    s.box.style.maxWidth = (bounds.right - bounds.left) + 'px';
    const { left, top } = ReadMDReading.anchor({ bounds, first: rows[0], last: rows[rows.length - 1],
      width: s.box.offsetWidth, height: s.box.offsetHeight, rtl: document.documentElement.dir === 'rtl' });
    s.box.style.left = left + 'px'; s.box.style.top = top + 'px';
  }
  function schedule() {
    const s = active;
    if (!s || s.frame) return;
    s.frame = requestAnimationFrame(() => { s.frame = 0; place(s); });
  }
  function start(root, range, text) {
    close();
    const tab = getActiveTab();
    if (!tab || tab._restoreUnavailable || tab.mode === 'office-preview') return;
    const box = node('aside', 'box');
    const s = active = { box, tab, root, range, text, start: range.startContainer, end: range.endContainer,
      source: getCurrentDocumentText(), navigation: captureNavigationEpoch(), head: window.ReadMDReview?.snapshot(tab),
      generation: tab.editGeneration, input: tab.inputGeneration, path: tab.path, revision: tab.revision,
      editing: state.editing, doc: window.cmView?.state.doc, language: i18n.currentLang,
      writeFile: Boolean(!state.editing && tab.path && !tab.isDirty && !tab.isVirtual && !tab.browserCopy && tab.mode === 'file'),
      size: new ResizeObserver(schedule), changes: new MutationObserver(schedule) };
    box.id = 'rd-selection';
    box.setAttribute('aria-label', t('reading.tools'));
    box.setAttribute('role', 'group');
    box.addEventListener('mousedown', e => { if (e.target.closest('button')) e.preventDefault(); });
    document.body.appendChild(box);
    s.size.observe(box); s.size.observe(root);
    s.changes.observe(root, { childList: true, subtree: true, characterData: true });
    return s;
  }
  function expand(s, key) {
    s.expanded = true;
    if (window.CSS?.highlights && window.Highlight) CSS.highlights.set('readmd-reading', new Highlight(s.range));
    s.box.classList.add('is-open');
    const header = node('div', 'row');
    const title = node('strong', 'title', t(key));
    const quote = node('blockquote', 'quote', s.text);
    quote.dir = 'auto';
    const status = node('div', 'status');
    status.setAttribute('role', 'status');
    header.append(title, button('close', 'toolbar.close', close));
    s.box.replaceChildren(header, quote, status);
    return { title, status };
  }
  function canNote(s) {
    return !!s.tab && !s.tab.is_code && !s.tab._renamePending && !s.tab._renameInFlight && !window.ReadMDCollaborationShare?.bound?.(s.tab) &&
      window.ReadMDCollaborationShare?.canEdit?.() !== false && (!s.editing || !!s.doc);
  }
  function note(s, initial = '', existing = null) {
    if (!current(s) || !canNote(s)) return;
    const target = existing || ReadMDAiSelection.mapRange(s.source, s.root, s.range, {
      forNote: true, breaks: !!state.breakOnSingleNewline, partial: !s.editing && !!state.pagination?.enabled,
    });
    const { status } = expand(s, 'reading.note');
    if (!target) { status.textContent = t('reading.unmapped'); place(s); return; }
    const field = node('textarea', 'thought');
    field.rows = 4; field.dir = 'auto'; field.maxLength = 24000;
    field.setAttribute('aria-label', field.placeholder = t('reading.thought'));
    const draft = drafts.get(s.tab);
    const resume = draft && draft.source === s.source && draft.from === target.from && draft.to === target.to;
    field.value = resume ? draft.value : existing?.thought || initial;
    const row = node('div', 'row');
    const save = button('saveNote', s.writeFile ? 'dialog.save' : 'editor.insert', () => submit());
    const remove = existing?.removal && button('remove', 'ai.delete', () => {
      remove.hidden = true;
      confirm.hidden = false;
    });
    const confirm = button('confirm', 'dialog.confirm', () => submit(true));
    confirm.hidden = true;
    const update = () => {
      drafts.set(s.tab, { source: s.source, from: target.from, to: target.to, value: field.value });
      save.disabled = !field.value.trim() || field.value.trim() === existing?.thought;
    };
    field.addEventListener('input', () => {
      if (remove) remove.hidden = !!field.value.trim() && field.value.trim() !== existing.thought;
      confirm.hidden = true; update();
    });
    field.addEventListener('keydown', event => {
      if ((event.key === 'Enter' || event.key.toLowerCase() === 's') && (event.metaKey || event.ctrlKey) && !event.isComposing) {
        event.preventDefault(); event.stopPropagation();
        if (!save.disabled) void submit();
      }
    });
    async function submit(deleting = false) {
      if (field.readOnly || (!deleting && save.disabled) || !current(s)) return;
      save.disabled = confirm.disabled = field.readOnly = true;
      status.textContent = t('app.loading');
      try {
        const edits = deleting ? existing.removal
          : existing ? ReadMDNotes.revise(existing, field.value) : ReadMDNotes.create(s.source, target, field.value);
        await ReadMDNotes.commit(s, edits, () => current(s) && canNote(s));
        drafts.delete(s.tab);
        if (active === s) close();
      } catch (error) {
        if (active !== s) return;
        status.textContent = t(error.code === 'review_stale_generation' ? 'error.review_save_conflict' : 'review.conflict');
        field.readOnly = confirm.disabled = false; update();
      }
    }
    if (remove) row.append(remove, confirm);
    row.append(button('copy', 'editor.copy', () => copyText(field.value)), save);
    s.box.append(field, row);
    update(); place(s); field.focus({ preventScroll: true });
  }
  const readingActions = { translate: 'reading.translate', explain: 'ai.explain', summary: 'ai.action.summary', ask: 'reading.ask' };
  function chat(s, initial) {
    if (!current(s) || moduleBlocked('ai')) return;
    const { title, status } = expand(s, readingActions[initial]);
    const history = node('div', 'history'), row = node('div', 'row');
    const question = node('textarea', 'question');
    question.rows = 1; question.dir = 'auto'; question.maxLength = 4000;
    question.setAttribute('aria-label', question.placeholder = t('reading.ask'));
    const send = button('send', 'ai.send', () => run('ask', question.value.trim()));
    const stop = button('stop', 'ai.stop', () => s.controller?.abort());
    const retry = button('regen', 'plugin.retry', () => run(last.action, last.question));
    const settings = button('connect', 'ai.settings', () => {
      close(); openAiModal('ai-settings-modal', $('btn-ai'));
    });
    let turns = [], last, pending;
    const languages = node('select', 'language');
    if (initial === 'translate') {
      for (const [id, lang] of Object.entries(i18n.meta)) languages.add(new Option(lang.native, id));
      languages.value = s.language;
      languages.setAttribute('aria-label', t('menu.lang'));
      languages.onchange = () => { s.language = languages.value; void run('translate'); };
      title.after(languages);
    }
    function busy(value) {
      send.disabled = !question.value.trim() || value;
      send.hidden = value; stop.hidden = !value; languages.disabled = value;
      status.textContent = value ? t('ai.thinking') : '';
      retry.hidden = settings.hidden = true;
      history.setAttribute('aria-busy', String(value));
    }
    async function run(action, prompt = '') {
      if (!current(s) || s.controller || (action === 'ask' && !prompt)) return;
      if (s.text.length > 120000) { status.textContent = t('review.limit'); return; }
      const controller = s.controller = new AbortController();
      const input = last = { text: s.text, locale: i18n.currentLang, language: s.language, action, question: prompt,
        turns: action === 'ask' ? turns : [] };
      busy(true);
      if (action === 'translate') { turns = []; history.replaceChildren(); }
      pending?.remove();
      const item = pending = node('div', 'turn');
      const answer = node('div', 'answer');
      answer.dir = 'auto';
      if (prompt) { const q = node('div', 'prompt', prompt); q.dir = 'auto'; item.append(q); }
      item.append(answer); history.append(item);
      if (question.value.trim() === prompt) question.value = '';
      history.scrollTop = history.scrollHeight;
      try {
        const result = await ReadMDReading.ask({ input, signal: controller.signal, current: () => current(s),
          onDelta(value) {
            const follow = history.scrollHeight - history.clientHeight - history.scrollTop < 40;
            status.textContent = '';
            answer.textContent = value;
            if (follow) history.scrollTop = history.scrollHeight;
          } });
        if (!current(s)) return;
        pending = null; busy(false);
        turns.push({ prompt: ReadMDReading.prompt(input), answer: result });
        if (turns.length > 6) { turns.shift(); history.firstElementChild.remove(); }
        const actions = node('div', 'actions');
        actions.append(button('copy', 'ai.copy', () => copyText(result)));
        if (canNote(s)) actions.append(button('note', 'reading.note', () => {
          if (!s.controller) note(s, result);
        }));
        item.append(actions);
      } catch (error) {
        if (!current(s)) return;
        busy(false);
        const missing = error.code === 'ai_not_configured';
        status.textContent = error.name === 'AbortError' ? t('ai.stopped') :
          missing ? t('ai.connectTitle') : aiErrorHint(error).summary;
        settings.hidden = !missing && ![401, 403].includes(error.status);
        retry.hidden = missing;
        if (!question.value) question.value = prompt;
        send.disabled = !question.value.trim();
      } finally {
        if (s.controller === controller) s.controller = null;
        if (active === s && !current(s)) close();
      }
    }
    question.oninput = () => { send.disabled = !!s.controller || !question.value.trim(); };
    question.onkeydown = event => {
      if (event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
        event.preventDefault(); if (!send.disabled) send.click();
      }
    };
    const feedback = node('div', 'feedback');
    feedback.append(status, settings, retry);
    row.append(question, send, stop);
    s.box.append(history, feedback, row); busy(false); place(s);
    if (initial === 'ask') question.focus({ preventScroll: true }); else void run(initial);
  }
  function show() {
    const selected = window.getSelection();
    if (active?.expanded || selecting || !enabled.checked || !selected?.rangeCount || selected.isCollapsed || window.ReadMDModal?.top()) return;
    const range = selected.getRangeAt(0).cloneRange();
    const root = $(state.editing ? 'preview-pane' : 'content');
    if (!root || !root.contains(range.commonAncestorContainer)) return;
    for (const edge of [range.startContainer, range.endContainer]) {
      const el = edge.nodeType === 1 ? edge : edge.parentElement;
      if (!el?.closest('.markdown-body') || el.closest(ignored)) return;
    }
    // A selection crossing two paragraphs may include line numbers, buttons
    // or an earlier note marker. Those are not part of the author's text.
    let text = selected.toString().trim();
    if (range.startContainer !== range.endContainer) {
      const fragment = range.cloneContents();
      const controls = fragment.querySelectorAll(ignored);
      if (controls.length) {
        for (const el of controls) el.remove();
        for (const el of fragment.querySelectorAll('br,p,li,h1,h2,h3,h4,h5,h6')) el.after('\n');
        text = fragment.textContent.trim();
      }
    }
    if (!text) return;
    const s = start(root, range, text);
    if (!s) return;
    const bar = node('div', 'row');
    const action = name => button(name, readingActions[name], () => chat(s, name));
    bar.append(action('translate'), action('explain'), action('summary'));
    if (canNote(s)) bar.append(button('note', 'reading.note', () => note(s)));
    bar.append(action('ask'), button('copy', 'editor.copy', () => copyText(text)));
    s.box.append(bar); place(s);
  }
  function queue() {
    clearTimeout(timer);
    timer = setTimeout(show, 80);
  }
  try { enabled.checked = localStorage.getItem('readmd-reading-tools') !== 'off'; } catch (_) {}
  enabled.onchange = () => {
    close();
    try { localStorage.setItem('readmd-reading-tools', enabled.checked ? 'on' : 'off'); } catch (_) {}
  };
  document.addEventListener('pointerdown', event => {
    if (active?.box.contains(event.target)) return;
    close();
    selecting = event.button === 0 && !!event.target.closest('#content .markdown-body, #preview-pane');
  }, true);
  document.addEventListener('pointerup', () => { if (selecting) { selecting = false; queue(); } }, true);
  document.addEventListener('pointercancel', () => { selecting = false; }, true);
  document.addEventListener('selectionchange', () => {
    if (selecting || active?.box.contains(document.activeElement)) return;
    const sel = window.getSelection();
    if (active && !active.expanded && sel?.isCollapsed) close();
    if (sel && !sel.isCollapsed && !active?.expanded && $(state.editing ? 'preview-pane' : 'content')?.contains(sel.anchorNode)) queue();
  });
  document.addEventListener('click', event => {
    const ref = event.target.closest('.rd-fnref[data-note-label^="rdn-"]');
    if (!ref || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
    const root = $(state.editing ? 'preview-pane' : 'content');
    if (!root?.contains(ref) || !canNote({ tab: getActiveTab(), editing: state.editing, doc: window.cmView?.state.doc })) return;
    const existing = ReadMDNotes.find(getCurrentDocumentText(), ref.dataset.noteLabel);
    if (!existing) return;
    event.preventDefault(); event.stopPropagation();
    const range = document.createRange(); range.selectNodeContents(ref);
    const s = start(root, range, existing.quote);
    if (s) note(s, '', existing);
  }, true);
  window.addEventListener('keydown', event => {
    if (!active || event.isComposing || event.keyCode === 229 || window.ReadMDModal?.top()) return;
    if (event.key === 'Escape') { event.preventDefault(); event.stopPropagation(); close(); }
    else if (event.key === 'Tab' && !event.shiftKey && !active.expanded && !active.box.contains(document.activeElement)) {
      event.preventDefault(); active.box.querySelector('button').focus({ preventScroll: true });
    }
  }, true);
  window.addEventListener('scroll', event => { if (active && !active.box.contains(event.target)) schedule(); }, true);
  window.addEventListener('resize', schedule);
  for (const name of ['readmd:modal-opened', 'readmd:language-changed', 'pagehide']) window.addEventListener(name, close);
  window.addEventListener('readmd:document-transaction', event => { if (active && event.detail.tabId === active.tab.id) close(); });
})();
