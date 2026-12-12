'use strict';

/* Recognition is explicit. Opening a file never opts it into a model run.
   Capture the mode before the picker opens, including a multi-file selection. */
const ReadMDOcr = (() => {
  const engine = 'paddleocr-vl-1.8';
  const modes = new Map([['text', 'editor.text'], ['table', 'editor.table'], ['formula', 'academic.equation']]);
  function configure(available) {
    const picker = $('ocr-mode');
    if (!picker) return;
    picker.hidden = !available;
    if (!available) { picker.value = ''; return; }
    const labels = [_t('export.presetDefault'), ...Array.from(modes.values(), key => _t(key))];
    if (picker.options.length === labels.length && labels.every((label, i) => picker.options[i].text === label)) return;
    const selected = picker.value;
    const group = document.createElement('optgroup');
    group.label = 'PaddleOCR-VL-1.8';
    Array.from(modes.keys()).forEach((value, i) => group.append(new Option(labels[i + 1], value)));
    picker.replaceChildren(new Option(labels[0], ''), group);
    picker.value = modes.has(selected) ? selected : '';
    picker.title = group.label;
  }

  function selected() {
    const picker = $('ocr-mode');
    return picker && !picker.hidden && modes.has(picker.value) ? picker.value : '';
  }

  async function request(path, job) {
    const params = new URLSearchParams({ p: path });
    if (job.mode) { params.set('engine', engine); params.set('mode', job.mode); }
    const tasks = window.ReadMDTask;
    const send = async () => {
      const r = await apiFetch('/api/ocr?' + params);
      return { r, d: await r.json() };
    };
    busy(true);
    const cancel = document.createElement('button');
    try {
      if (!tasks) return await send();
      const id = tasks.newTaskId('ocr');
      params.set('task_id', id);
      cancel.className = 'ocr-cancel hidden';
      cancel.type = 'button';
      cancel.textContent = _t('task.cancel');
      $('busy').append(cancel);
      return await tasks.run(id, send, { cancel: { button: cancel, id, onState(result) {
        if (result === 'cancelling') job.cancelled = true;
        if (result === 'unknown') showToast(_t('task.cancelRetry'));
      } } });
    } finally {
      cancel.remove();
      busy(false);
    }
  }
  return Object.freeze({ configure, selected, request });
})();

async function ocrFile(path, job = { mode: '' }) {
  const recognize = async () => {
    // Native file paths and the original-image link must agree on separators.
    if (/^[A-Za-z]:[\\/]/.test(path)) path = path.replace(/\\/g, '/');
    if (!job.mode) {
      if (window.ReadMDCapabilities && !await window.ReadMDCapabilities.ensure('ocr')) return false;
      if (!await ensureModule('ocr')) return false;
    }
    try {
      let { r, d } = await ReadMDOcr.request(path, job);
      if (d.error_code === 'pdf_engine_unavailable' && !job.cancelled && window.ReadMDCapabilities) {
        if (!await window.ReadMDCapabilities.ensure('pdfium')) return false;
        ({ r, d } = await ReadMDOcr.request(path, job));
      }
      if (job.cancelled || d.error_code === 'cancelled') {
        job.cancelled = true;
        showToast(_t('task.cancelled'));
        return false;
      }
      if (!r.ok) { showToast(apiMessage(d, 'toast.ocrFail')); return false; }
      if (!d.content || d.empty) {
        window.ReadMDConversionReport?.show(d.fidelity_report, d.name || path);
        showToast(apiMessage(d, 'toast.ocrNoText'));
        return false;
      }
      await renderVirtual('ocr', d.name, d.dir, d.content, d.fixes);
      window.ReadMDConversionReport?.show(d.fidelity_report, d.name || path);
      return true;
    } catch (e) { showToast(_t('toast.ocrFailPrefix') + e.message); return false; }
  };
  return window.ReadMDTask ? window.ReadMDTask.run('ocr:' + path, recognize) : recognize();
}

async function processOcrSelection(files, upload = false, mode = ReadMDOcr.selected()) {
  const run = async () => {
    let ok = 0, failed = 0;
    const job = { mode, cancelled: false };
    if (files.length > 1) showToast(_t('toast.batchOcrStarting', { count: files.length }), 3000);
    for (const file of files) {
      const path = upload ? await uploadFile(file) : file;
      if (path && await ocrFile(path, job)) ok++;
      else if (job.cancelled) return { ok, failed, cancelled: true };
      else failed++;
    }
    if (files.length > 1) showToast(_t('batch.summary', { ok, skipped: 0, failed }), 4200);
    return { ok, failed };
  };
  return window.ReadMDTask ? window.ReadMDTask.run('ocr-selection', run,
    { trigger: ['btn-ocr', 'w-ocr', 'ocr-mode'] }) : run();
}
