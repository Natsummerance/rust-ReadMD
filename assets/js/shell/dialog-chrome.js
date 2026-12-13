'use strict';

// Modal lifetime and focus remain with ReadMDModal. Decorate only app-owned
// headers, outside translated text nodes and never inside a document preview.
(() => {
  for (const control of document.querySelectorAll('button.command-icon[data-ui-icon]')) {
    control.innerHTML = window.ReadMDIcon(control.dataset.uiIcon);
  }
  for (const input of document.querySelectorAll('.tool-search')) {
    input.insertAdjacentHTML('afterbegin', window.ReadMDIcon('search'));
  }
  const categoryIcons = {all:'puzzle',ocr:'scan',document:'paper',audio:'audio',web:'globe',tools:'wrench'};
  for (const tab of document.querySelectorAll('#plugin-category-tabs [data-category]')) {
    tab.insertAdjacentHTML('afterbegin',window.ReadMDIcon(categoryIcons[tab.dataset.category]));
  }
  document.getElementById('ai-tpl-btn')?.insertAdjacentHTML('afterbegin',window.ReadMDIcon('book'));
  const symbols = new Map(Object.entries({
    'ai-settings': 'gear', 'ai-history': 'clock', 'pet-settings': 'paw', history: 'clock',
    'document-history': 'history', img: 'image', formula: 'sigma', tpl: 'book',
    'skill-create': 'sparkle', share: 'share', fix: 'wrench', export: 'export',
    convert: 'convert', plugin: 'puzzle', update: 'update', lang: 'language', table: 'table',
    'style-custom': 'brush', 'code-chunk': 'code', diagram: 'graph', 'doc-import': 'link',
    frontmatter: 'paper', 'media-transcribe': 'audio', 'publication-style': 'brush',
    'document-refactor': 'link', 'diagram-repair': 'wrench', 'openapi-review': 'code',
    'conversion-fidelity': 'paper', 'export-preview': 'paper', 'capability-install': 'puzzle', ink: 'pen',
  }));
  window.addEventListener('readmd:modal-opened', ({ detail }) => {
    const id = detail?.id;
    const symbol = id && symbols.get(id.replace(/-modal$/, ''));
    if (!symbol) return;
    const root = document.getElementById(id);
    if (id === 'img-modal') {
      const hint = root?.querySelector('#img-hint');
      if (hint && !hint.querySelector('svg')) hint.insertAdjacentHTML('afterbegin', window.ReadMDIcon('image'));
    }
    const panel = root?.firstElementChild;
    if (!panel) return;
    let head = panel.querySelector(':scope > :is(.export-head,.modal-header,.fix-header,.ink-head)');
    // Short forms have only a title. Keep the original labelled element,
    // including its id, instead of replacing its contents or event handlers.
    if (!head && panel.matches('.capability-install-box,.document-refactor-box,.publication-style-box')) {
      const heading = panel.querySelector(':scope > h2');
      if (!heading || panel.querySelector(':scope > .dialog-heading')) return;
      head = document.createElement('header');
      heading.before(head);
      head.append(heading);
    }
    if (!head || head.querySelector('.dialog-symbol')) return;
    const title = head.querySelector(':scope > :is(h2,h3,div)');
    if (!title) return;
    head.classList.add('dialog-heading');
    const icon = document.createElement('span');
    icon.className = 'dialog-symbol';
    icon.setAttribute('aria-hidden', 'true');
    icon.innerHTML = window.ReadMDIcon(symbol);
    title.before(icon);
    const close = head.querySelector('button:is([id$="-close"], [id$="-close-x"], .modal-close, [data-modal-close])');
    if (close && !close.querySelector('svg') &&
        (close.dataset.i18n === 'toolbar.close' || /^[×✕✖✗x]$/i.test(close.textContent.trim()))) {
      // A later language change must update the label, not replace the icon.
      if (close.dataset.i18n === 'toolbar.close') delete close.dataset.i18n;
      close.dataset.i18nAria ||= 'toolbar.close';
      close.dataset.i18nTitle ||= 'toolbar.close';
      close.setAttribute('aria-label', close.getAttribute('aria-label') || i18n.t(close.dataset.i18nAria));
      close.title ||= i18n.t(close.dataset.i18nTitle);
      close.innerHTML = window.ReadMDIcon('close');
    }
    if (close?.querySelector('svg') && !close.textContent.trim()) close.classList.add('dialog-dismiss');
  });
})();
