'use strict';
// Exercise the installed desktop components with the normal CSP and authenticated
// kernel. All documents, UI preferences and the model catalog are local fixtures.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { ROOT, openOwned, sha, until } = require('./owned-browser-host.cjs');
const { options } = require('./v006-table-clipboard-kernel.cjs');

async function main() {
  const args = options(process.argv.slice(2));
  const checks = [], thumbs = [];
  let app, file, catalogs = 0;
  const service = http.createServer((req, res) => {
    catalogs++;
    res.writeHead(200, { 'Content-Type': 'application/json' });
    res.end(JSON.stringify({ object: 'list', data: [{ id: 'fixture' }] }));
  });
  await new Promise(resolve => service.listen(0, '127.0.0.1', resolve));
  try {
    app = await openOwned(args.evidence, async (api, paths) => {
      file = path.join(paths.documents, '排版.md');
      fs.writeFileSync(file, '# 排版\n\n文本与公式\n');
      const result = await api('/api/ai/config', {
        providers: [{ id: 'custom:surface', name: 'Fixture', category: 'local', format: 'openai', mode: 'chat',
          base_url: 'http://127.0.0.1:' + service.address().port + '/v1', models: ['fixture'] }],
        current: { provider_id: 'custom:surface', model: 'fixture' },
      });
      assert.equal(result.ok, true);
    }, { binary: args.bin, playwright: args.playwright });
    const { page } = app;
    page.setDefaultTimeout(5000);
    await page.setViewportSize({ width: 1024, height: 680 });
    page.on('response', r => {
      const u = new URL(r.url());
      if (u.pathname === '/api/pets/thumb') thumbs.push([r.status(), Array.from(u.searchParams.keys())]);
    });
    const close = async selector => {
      await page.locator(selector).click();
      await until(() => page.evaluate(() => !ReadMDModal.top()), 'dialog close');
    };
    await page.evaluate(f => loadFile(f), file);
    await page.evaluate(() => openPetSettings());
    await page.locator('.pet-card-art.pet-authored-preview').nth(2).waitFor();
    assert(thumbs.length && thumbs.every(([status, keys]) => status === 200 && keys.join() === 'slug'));
    checks.push('gallery decodes protected thumbnails without URL credentials');
    await close('#pet-settings-close');

    // Reopening must not insert a second heading or clip the last line.
    for (let i = 0; i < 2; i++) {
      await page.evaluate(() => openTplModal());
      await page.locator('#tpl-box .dialog-symbol').waitFor();
      assert(await page.evaluate(() => {
        const box = document.querySelector('#tpl-box');
        const note = box.querySelector(':scope > .fix-note');
        return note.clientHeight >= parseFloat(getComputedStyle(note).lineHeight) - 1 &&
          note.getBoundingClientRect().bottom <= box.getBoundingClientRect().bottom &&
          [...box.querySelectorAll('[data-ui-icon]')].every(b => b.querySelector('svg') && b.title && b.getAttribute('aria-label'));
      }));
      await close('#tpl-close');
    }
    checks.push('repeated template dialog has one heading, named icons and a visible footer');

    await page.evaluate(() => openAiModal('ai-settings-modal', $('btn-ai')));
    await page.evaluate(() => loadAiModels());
    assert(catalogs > 0);
    assert(await page.locator('#ai-models-btn').evaluate(b => !!b.querySelector('svg') && !b.disabled && !b.hasAttribute('aria-busy')));
    checks.push('refresh keeps the model control visible and usable');
    await close('#ai-settings-close');

    await page.evaluate(async () => { await i18n.setLanguage('de', false); openWebDialog(); });
    await page.locator('#url-render').waitFor();
    assert(await page.locator('.url-actions-grid button:visible').evaluateAll(buttons =>
      buttons.length === 2 && buttons.every(b => b.scrollWidth <= b.clientWidth + 1 && b.scrollHeight <= b.clientHeight + 1)));
    checks.push('long web conversion labels fit their actions');
    await close('#url-close');

    await page.evaluate(async () => {
      await i18n.setLanguage('ar', false);
      await openExportModal();
      document.getElementById('export-tab-html').click();
    });
    await page.locator('#export-preview-mini-content .export-html-frame').waitFor();
    assert(await page.evaluate(() => {
      const el = document.getElementById('export-preview-mini-content');
      const host = el.getBoundingClientRect(), frame = el.querySelector('iframe').getBoundingClientRect();
      return document.documentElement.dir === 'rtl' && frame.width > 0 && Math.abs(host.left - frame.left) < 2;
    }));
    await page.locator('#export-preview-card').click();
    const dismiss = page.locator('#export-preview-close svg');
    await dismiss.waitFor();
    assert(await dismiss.evaluate(s => getComputedStyle(s).stroke !== 'none'));
    await page.locator('#export-preview-close').click();
    await page.locator('#export-preview-modal').waitFor({ state: 'hidden' });
    await close('#export-close');
    checks.push('RTL thumbnail fits the page and enlarged preview has a working close icon');
    assert.deepEqual(app.errors, []);
    assert.equal(fs.readFileSync(file, 'utf8'), '# 排版\n\n文本与公式\n');
    const report = { binary: sha(fs.readFileSync(args.bin)), boot: sha(fs.readFileSync(path.join(ROOT, 'assets/readmd.boot.js'))), checks };
    fs.writeFileSync(path.join(args.evidence, 'result.json'), JSON.stringify(report, null, 2));
    console.log(checks.join('\n'));
  } finally {
    service.closeAllConnections();
    service.close();
    if (app) await app.close();
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
