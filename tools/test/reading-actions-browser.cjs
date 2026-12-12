'use strict';
// Opt-in integration: actual kernel, strict auth and CSP, isolated documents,
// deterministic protocol provider. No external AI, credentials or user data.
const fs = require('node:fs'), path = require('node:path'), http = require('node:http');
const assert = require('node:assert/strict');
const { ROOT, sha, openOwned, until, pause } = require('./owned-browser-host.cjs');
const { options } = require('./v006-table-clipboard-kernel.cjs');

async function main() {
  const args = options(process.argv.slice(2)), output = args.evidence;
  const report = { checks: [], boot: sha(fs.readFileSync(ROOT + '/assets/readmd.boot.js')), binary: sha(fs.readFileSync(args.bin)) };
  const requests = [];
  let app, mode = 'json', stream, closed = false;
  const service = http.createServer(async (req, res) => {
    let raw = '';
    for await (const data of req) raw += data;
    requests.push(JSON.parse(raw).messages);
    if (mode === 'stream') {
      res.writeHead(200, { 'content-type': 'text/event-stream' });
      const frame = choice => res.write('data: ' + JSON.stringify({ choices: [choice] }) + '\n\n');
      frame({ delta: { content: '短时' } });
      res.on('close', () => { closed = true; });
      stream = () => { frame({ delta: { content: '记忆' }, finish_reason: 'stop' }); res.end('data: [DONE]\n\n'); };
      return;
    }
    res.writeHead(200, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ choices: [{ message: { content: mode === 'follow' ? '与工作记忆有关。' : 'mémoire à court terme' }, finish_reason: 'stop' }] }));
  });
  await new Promise(resolve => service.listen(0, '127.0.0.1', resolve));
  const original = '\ufeff# 学习笔记\r\n\r\n第一处 **short-term memory**。\r\n\r\n第二处 😀 **short-term memory** 是术语。\r\n\r\nPRIVATE_CONTROL\r\n';
  let file;
  try {
    app = await openOwned(output, async (api, paths) => {
      file = path.join(paths.documents, '阅读😀.md'); fs.writeFileSync(file, original);
      await api('/api/ai/config', { providers: [{ id: 'custom:reading', name: 'Reading fixture', category: 'local', format: 'openai',
        mode: 'chat', base_url: 'http://127.0.0.1:' + service.address().port + '/v1', models: ['owned-fixture'] }],
        current: { provider_id: 'custom:reading', model: 'owned-fixture' } });
    }, { binary: args.bin, playwright: args.playwright });
    const { page } = app;
    const check = label => { report.checks.push(label); console.log(label); };
    const press = name => page.locator('#rd-selection [data-action="' + name + '"]').last().click({ timeout: 3000 });
    const select = async () => {
      await page.locator('#content strong').nth(1).evaluate(el => {
        const range = document.createRange(); range.selectNodeContents(el);
        const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
      });
      await page.locator('#rd-selection').waitFor({ state: 'visible', timeout: 2500 });
    };
    const shot = name => page.screenshot({ path: path.join(output, name + '.png') });
    await page.evaluate(async file => { await loadFile(file); state.ai.config = null; }, file);
    await select(); await shot('tools');
    assert.equal(requests.length, 0);
    mode = 'stream'; await press('translate');
    await until(async () => (await page.locator('.rd-select-answer').textContent()) === '短时', 'first delta', 3500);
    stream();
    await page.locator('.rd-select-actions').waitFor(); await shot('translated');
    assert.match(JSON.stringify(requests[0]), /zh-CN/);
    assert.match(JSON.stringify(requests[0]), /short-term memory/);
    assert.doesNotMatch(JSON.stringify(requests[0]), /PRIVATE_CONTROL|第一处|第二处/);
    assert.equal(await page.locator('#ai-panel').isVisible(), false);
    check('selection alone is silent, explicit translation streams only the excerpt in the UI language');
    mode = 'json'; await page.locator('.rd-select-language').selectOption('fr');
    await until(async () => (await page.locator('.rd-select-answer').textContent()) === 'mémoire à court terme', 'French');
    assert.match(JSON.stringify(requests[1]), /into fr/);
    mode = 'follow'; await page.locator('.rd-select-question').fill('有何关联？');
    await page.locator('.rd-select-question').press('Enter');
    await until(async () => await page.locator('.rd-select-actions').count() === 2, 'follow-up');
    assert.match(JSON.stringify(requests[2]), /mémoire à court terme/);
    assert.match(JSON.stringify(requests[2]), /有何关联/);
    assert.equal(fs.readFileSync(file, 'utf8'), original);
    assert.equal(await page.evaluate(() => state.ai.messages.length), 0);
    check('language override and follow-up retain only this selection and thread, without writing to disk');
    await press('note');
    const field = page.locator('.rd-select-thought');
    assert.equal(await field.inputValue({ timeout: 2000 }), '与工作记忆有关。');
    await field.fill('比较一下容量限制\n\n结合课堂例子'); await shot('note');
    await press('saveNote');
    await until(() => fs.readFileSync(file, 'utf8').includes('容量限制'), 'note saved', 4500);
    const expected = original.replace('** 是术语','**[^rdn-1] 是术语') + '\r\n\r\n[^rdn-1]: 「short-term memory」 — 比较一下容量限制\r\n\r\n    结合课堂例子\r\n';
    assert.equal(fs.readFileSync(file, 'utf8'), expected);
    await page.locator('#content .rd-fnref').waitFor();
    assert.equal(await page.evaluate(() => state.editing || getActiveTab().isDirty), false);
    check('second repeated bold phrase annotated precisely, confirmed BOM/CRLF and clean reader state');
    await page.locator('#content .rd-fnref a').click();
    assert.equal(await field.inputValue(), '比较一下容量限制\n\n结合课堂例子');
    await field.fill('修订批注'); await press('saveNote');
    await until(() => fs.readFileSync(file, 'utf8').includes('修订批注'), 'revised note');
    const revised = expected.replace('比较一下容量限制\r\n\r\n    结合课堂例子','修订批注');
    assert.equal(fs.readFileSync(file, 'utf8'), revised);
    await page.evaluate(async () => { await toggleEdit(); cmUndo(); await ReadMDReview.flush(); });
    assert.equal(await page.evaluate(() => getEditContent().replace(/\r/g,'')), expected.slice(1).replace(/\r/g,''));
    await page.evaluate(async () => { cmRedo(); await ReadMDReview.flush(); });
    assert.equal(await page.evaluate(() => getEditContent().replace(/\r/g,'')), revised.slice(1).replace(/\r/g,''));
    await page.evaluate(async file => { await exitEdit(); await loadFile(file, { force: true }); }, file);
    await page.locator('#content .rd-fnref').waitFor();
    assert.match(await page.locator('#content .rd-footnotes').innerText(), /修订批注/);
    check('reopen marker, revise in place, single undo/redo, reread file');
    assert.equal(requests.length, 3);
    await select(); mode = 'stream'; closed = false; await press('translate');
    await until(async () => (await page.locator('.rd-select-answer').textContent()) === '短时', 'stop test');
    await press('stop');
    await until(() => closed, 'provider connection closed');
    await page.locator('.rd-select-regen').waitFor();
    await page.keyboard.press('Escape');
    assert.equal(await page.locator('#rd-selection').count(), 0);
    assert.equal(fs.readFileSync(file, 'utf8'), revised);
    check('stop cancels the real server stream, escape closes without changes');
    for (const [action, instruction] of [['explain', /plain language/], ['summary', /three short/]]) {
      const start = requests.length;
      await select(); mode = 'json'; await press(action);
      await page.locator('.rd-select-actions').waitFor({ timeout: 4000 });
      assert.equal(requests.length, start + 1);
      const payload = JSON.stringify(requests[start]);
      assert.match(payload, instruction);
      assert.match(payload, /short-term memory/);
      assert.doesNotMatch(payload, /PRIVATE_CONTROL|第一处|第二处|修订批注/);
      assert.equal(await page.locator('#ai-panel').isVisible(), false);
      mode = 'follow';
      await page.locator('.rd-select-question').fill('能举个例子吗？');
      await page.locator('.rd-select-question').press('Enter');
      await until(async () => await page.locator('.rd-select-actions').count() === 2, action + ' follow-up');
      assert.match(JSON.stringify(requests[start + 1]), /能举个例子吗/);
      assert.match(JSON.stringify(requests[start + 1]), /mémoire à court terme/);
      assert.doesNotMatch(JSON.stringify(requests[start + 1]), /PRIVATE_CONTROL/);
      await press('close');
      assert.equal(fs.readFileSync(file, 'utf8'), revised);
      check(action + ' stays inline with an isolated follow-up and unchanged source');
    }
    const marker = page.locator('#content .rd-fnref a');
    await page.evaluate(() => { getSelection().removeAllRanges(); document.body.dataset.theme = 'dark'; });
    await page.setViewportSize({ width: 1024, height: 680 });
    const pos = await page.locator('#content strong').nth(1).boundingBox();
    await page.mouse.move(pos.x + 1, pos.y + pos.height / 2);
    await page.mouse.down();
    await page.mouse.move(pos.x + pos.width - 1, pos.y + pos.height / 2, { steps: 12 });
    await pause(140);
    assert.equal(await page.locator('#rd-selection').count(), 0);
    await page.mouse.up();
    await press('note');
    await field.fill('临时批注，未确认'); await shot('dark');
    await page.keyboard.press('Escape');
    assert.equal(fs.readFileSync(file, 'utf8'), revised);
    check('real drag waits for mouse release, second note in same paragraph can be cancelled without a write');
    await select(); await page.locator('#btn-ai').click();
    await page.locator('#ai-context-excerpt').waitFor();
    assert.equal(await page.locator('#ai-context-excerpt').textContent(), 'short-term memory');
    await shot('panel');
    await page.locator('#ai-context-clear').click();
    assert.equal(await page.evaluate(() => getAiTargetText().isSelection), false);
    assert.equal(await page.locator('.ai-starter-grid button').count(), 6);
    await page.locator('#ai-close').click();
    check('assistant shows selected quote and returns to whole document on explicit clear');

    await page.evaluate(() => { document.body.dataset.theme = 'sepia'; });
    await select(); mode = 'stream'; await press('ask');
    await page.locator('.rd-select-question').fill('第一问');
    await page.locator('.rd-select-question').press('Enter');
    await until(async () => (await page.locator('.rd-select-answer').textContent()) === '短时', 'switch test');
    await page.evaluate(async () => { await renderVirtual('clipboard','Other.md','','# Other\n\nOther text.', []); });
    await until(async () => !await page.locator('#rd-selection').count(), 'close on navigation');
    assert.equal(await page.evaluate(() => getAiTargetText().isSelection), false);
    assert.equal(fs.readFileSync(file, 'utf8'), revised);
    check('a new document never inherits the in-flight excerpt or note');
    await page.evaluate(async () => { await switchTab(state.tabs[0].id); });
    await marker.waitFor();
    await marker.click(); await press('remove');
    assert.equal(fs.readFileSync(file, 'utf8'), revised);
    await press('confirm');
    await until(() => fs.readFileSync(file, 'utf8') === original, 'remove both note edits');
    await until(async () => !(await marker.count()), 'remove reference');
    check('two-step delete removes just the generated ref and definition, restoring original bytes');
    await page.evaluate(() => {
      const range = document.createRange();
      const [first, second] = document.querySelectorAll('#content strong');
      range.setStart(first.firstChild, 0); range.setEndAfter(second);
      getSelection().removeAllRanges(); getSelection().addRange(range);
    });
    await press('note');
    assert.equal(await field.count(), 0);
    assert.ok(await page.locator('.rd-select-status').textContent());
    await page.keyboard.press('Escape');
    assert.equal(fs.readFileSync(file, 'utf8'), original);
    check('cross-paragraph annotation refuses ambiguous writes without changing the source');
    await page.evaluate(async () => { await toggleEdit(); setPvLayout('right'); await renderPreview(); });
    await page.locator('#preview-pane strong').nth(1).evaluate(el => {
      const range = document.createRange(); range.selectNodeContents(el);
      const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
    });
    await press('note'); await field.fill('修订批注'); await press('saveNote');
    await until(() => page.evaluate(() => getEditContent().includes('修订批注')), 'preview note');
    assert.equal(fs.readFileSync(file, 'utf8'), original);
    await page.evaluate(async () => { await ReadMDReview.flush(); cmUndo(); await ReadMDReview.flush(); });
    assert.equal(await page.evaluate(() => getEditContent().replace(/\r/g, '')), original.slice(1).replace(/\r/g, ''));
    await page.evaluate(async () => { cmRedo(); await ReadMDReview.flush(); await saveEdit({ exitAfterSave: true }); });
    await marker.waitFor();
    assert.equal(fs.readFileSync(file,'utf8'), revised);
    check('preview notes remain drafts, undo/redo as a single edit and persist only on explicit save');
    await marker.click(); await field.fill('不覆盖外部改动');
    await page.evaluate(() => { state.autoReload = false; });
    fs.writeFileSync(file, revised + 'external\r\n');
    await press('saveNote');
    await until(async () => (await page.locator('.rd-select-status').innerText()).length > 6, 'external conflict', 3500);
    assert.equal(fs.readFileSync(file, 'utf8'), revised + 'external\r\n');
    assert.equal(await field.inputValue(), '不覆盖外部改动');
    check('external modification blocks note write and keeps the typed thought');
    await press('close');
    const longFile = path.join(path.dirname(file), '长文.md');
    const body = '# 课堂笔记\n\n' + ('记忆实验记录。'.repeat(135) + '\n\n').repeat(171) +
      '## 再认线索\n\n样本代号 RT-4852。\n\n' + ('课堂讨论。'.repeat(145) + '\n\n').repeat(152) + '课程结束。';
    fs.writeFileSync(longFile, body);
    await page.evaluate(async f => { await loadFile(f); await loadAiConfig(); }, longFile);
    const before = requests.length;
    mode = 'json';
    await page.locator('#btn-ai').click();
    await page.locator('#ai-prompt').fill('再认线索这一节使用的样本代号是什么？');
    await page.locator('#ai-run').click();
    await until(() => requests.length > before, 'long document sent', 8000);
    await until(() => page.evaluate(() => !state.ai.busy && !state.ai.preparing), 'long document reply');
    const payload = JSON.stringify(requests[before]);
    assert.match(payload, /Partial source excerpts/);
    assert.match(payload, /RT-4852/);
    assert.doesNotMatch(payload, /PRIVATE_CONTROL/);
    assert.ok(payload.length < 125000);
    assert.equal(payload.split('RT-4852').length, 2);
    assert.doesNotMatch(requests[before].find(m => m.role === 'system').content, /RT-4852/);
    assert.equal(await page.evaluate(() => state.ai.lastSelection?.partial), true);
    assert.equal(await page.evaluate(() => $('ai-output').innerText.includes(i18n.t('ai.scopeExcerpt'))), true);
    await page.locator('#ai-prompt').fill('它有什么作用？');
    await page.locator('#ai-run').click();
    await until(() => requests.length > before + 1, 'follow-up sent', 8000);
    await until(() => page.evaluate(() => !state.ai.busy && !state.ai.preparing), 'follow-up reply');
    const follow = JSON.stringify(requests[before + 1]);
    assert.equal(follow.split('RT-4852').length, 2);
    assert.match(follow, /使用的样本代号是什么/);
    assert.match(follow, /它有什么作用/);
    assert.ok(follow.length < 125000);
    const sourceId = await page.evaluate(() => state.activeTabId);
    await page.evaluate(() => applyAi());
    assert.notEqual(await page.evaluate(() => state.activeTabId), sourceId);
    assert.equal(fs.readFileSync(longFile, 'utf8'), body);
    assert.equal(fs.readFileSync(file, 'utf8'), revised + 'external\r\n');
    check('long document locates a middle passage, labels excerpts and applies only to a separate copy');
    assert.deepEqual(app.errors, []); report.passed = true;
  } finally {
    if (app) {
      report.errors = app.errors;
      if (!report.passed) {
        await app.page.screenshot({ path: path.join(output, 'failure.png') }).catch(() => {});
        console.log(app.errors, await app.page.evaluate(() => [document.querySelector('#rd-selection')?.innerText,document.querySelector('#toast')?.innerText]).catch(() => null));
      }
      await app.close();
    }
    service.closeAllConnections(); service.close();
    fs.writeFileSync(path.join(output, 'result.json'), JSON.stringify(report, null, 2));
  }
}
main().catch(error => { console.error(error); process.exitCode = 1; });
