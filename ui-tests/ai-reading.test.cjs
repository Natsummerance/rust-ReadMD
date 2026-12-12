'use strict';
const assert = require('node:assert/strict');
const test = require('node:test');
const fs = require('node:fs'), vm = require('node:vm');
const notes = require('../assets/js/reader/reading-notes.js');
const reading = require('../assets/js/features/ai-reading.js');
function load(file, context = {}) {
  const window = {};
  vm.runInNewContext(fs.readFileSync(require.resolve('../assets/js/' + file), 'utf8'), { ...context, window });
  return window;
}
const parse = load('reader/publication.js').ReadMDPublication.noteDefinitions;
const edit = (source, edits) => edits.reduceRight((s, e) => s.slice(0, e.from) + e.insert + s.slice(e.to), source);
function append(source, thought) {
  const to = source.trimEnd().length;
  return notes.create(source, { from: to - 2, to, at: to, text: '原文', displayText: '原文', exact: true }, thought, parse);
}

test('an annotation on the last repeated phrase round-trips with or without a final newline', () => {
  for (const ending of ['', '\n', '\n\n']) {
    const source = '原文😀原文' + ending;
    const edits = append(source, '想法');
    assert.equal(edits.length, ending ? 2 : 1);
    const next = edit(source, edits);
    assert.ok(next.startsWith('原文😀原文[^rdn-1]'));
    const found = notes.find(next, 'rdn-1', parse);
    assert.equal(found.quote, '原文');
    assert.equal(edit(next, found.removal), source);
  }
});

test('a thought is plain text, including blank lines, delimiters and literal markup', () => {
  const source = '读到原文';
  const thought = '「原意」& <script>\n\n$1 **保留** [^rdn-2] &#36;';
  const next = edit(source, append(source, thought));
  assert.doesNotMatch(next, /<script>|\[\^rdn-2\]/);
  const found = notes.find(next, 'rdn-1', parse);
  assert.equal(found?.thought, thought);
  const after = edit(next, notes.revise(found, '第一行\n\n新想法'));
  const revised = notes.find(after, 'rdn-1', parse);
  assert.equal(revised.thought, '第一行\n\n新想法');
  assert.equal(edit(after, revised.removal), source);
});

test('a note never consumes an existing label, shared reference or unrelated definition', () => {
  const source = '注释[^rdn-1]\n\n[^rdn-1]: 普通脚注\n\n原文';
  const next = edit(source, append(source, '想法'));
  assert.equal(notes.find(next, 'rdn-1', parse), null);
  assert.equal(notes.find(next + '\n\n[^rdn-2]', 'rdn-2', parse).removal, null);
  assert.equal(notes.find(next + '\n\n[^rdn-2]: other', 'rdn-2', parse), null);
  assert.equal(edit(next, notes.find(next, 'rdn-2', parse).removal), source);
});

test('ambiguous, stale and unrenderable note insertions fail closed', () => {
  for (const source of ['原文\n\n~~~md\n原文', '<!--\n原文', '改动']) {
    assert.throws(() => append(source, '想法'), { code: 'review_conflict' });
  }
  assert.throws(() => notes.create('原文', { exact: false }, '想法', parse), { code: 'review_conflict' });
  assert.throws(() => append('原文', '  '), { code: 'review_conflict' });
});

test('translation and follow-ups send the excerpt once and retain only bounded turns', () => {
  const input = { text: '「term」', locale: 'zh-CN', language: 'fr', turns: [], action: 'translate' };
  const first = reading.messages(input);
  assert.equal(first.length, 2);
  assert.match(first[0].content, /zh-CN/);
  assert.match(first[1].content, /into fr/);
  const turns = Array.from({ length: 8 }, (_, i) => ({ prompt: 'Q' + i, answer: 'A' + i }));
  const follow = reading.messages({ ...input, turns, action: 'ask', question: '例子？' });
  assert.equal(follow.length, 14);
  assert.match(follow[1].content, /Q2/);
  assert.equal(JSON.stringify(follow).split(input.text).length, 2);
  assert.equal(follow.at(-1).content, '例子？');
  assert.equal(turns[2].prompt, 'Q2');
});

test('selection tools clamp to the reading column and flip above the last line', () => {
  const input = { bounds: { left: 56, right: 800, top: 45, bottom: 660 }, width: 340, height: 260,
    first: { top: 488, left: 60, right: 740 }, last: { bottom: 564, left: 65, right: 748 } };
  assert.deepEqual(reading.anchor(input), { left: 460, top: 220 });
  assert.deepEqual(reading.anchor({ ...input, rtl: true }), { left: 56, top: 220 });
});

test('shared chat transport strips local metadata and rejects replies to a different task', async () => {
  let sent, task = 'other';
  const { ReadMDChatStream } = load('features/ai-chat-stream.js', { apiFetch: async (_, init) => {
    sent = JSON.parse(init.body);
    return Response.json({ text: 'hello', task_id: task });
  } });
  const body = { task_id: 'owner', messages: [{ role: 'user', content: 'quote', snapshot: 'do not send', path: 'private' }] };
  await assert.rejects(ReadMDChatStream.request(body), { code: 'ai_invalid_response' });
  assert.deepEqual(sent.messages, [{ role: 'user', content: 'quote' }]);
  task = 'owner';
  let answer;
  await ReadMDChatStream.request(body, { onDelta: text => { answer = text; } });
  assert.equal(answer, 'hello');
});
