'use strict';

/* Reading notes are ordinary Markdown footnotes. The two insertions are one
   manual transaction. Do not derive positions by searching for the quote. */
(function (root, factory) {
  if (typeof module === 'object' && module.exports) module.exports = factory();
  else root.ReadMDNotes = factory();
})(typeof window === 'undefined' ? null : window, () => {
  const literal = text => text.replace(/[&<>\x60*_~$\\[\]「」]/g, ch => '&#' + ch.charCodeAt(0) + ';');
  const decode = text => text.replace(/&#(\d{1,5});/g, (_, number) => String.fromCharCode(Number(number)));
  // Blank lines in a Markdown footnote have no continuation prefix. Leave
  // them empty, matching the reader's source map and avoiding trailing spaces.
  const serialize = text => literal(text.trim()).replace(/\r\n?/g, '\n')
    .split('\n').map((line, i) => !line.trim() ? '' : i ? '    ' + line : line).join('\n');
  const conflict = () => Object.assign(new Error('review_conflict'), { code: 'review_conflict' });
  const definitions = source => window.ReadMDPublication.noteDefinitions(source);

  function create(source, target, thought, notes = definitions) {
    const { from, to, at, text, displayText } = target;
    if (!target.exact || !displayText.trim() || !thought.trim() || source.slice(from, to) !== text ||
        !Number.isSafeInteger(at) || at < to || at > source.length) throw conflict();
    const used = new Set(Array.from(source.matchAll(/\[\^rdn-(\d+)\]/gi), m => Number(m[1])));
    let n = 1;
    while (used.has(n)) n++;
    const label = 'rdn-' + n, ref = '[^' + label + ']';
    const quote = literal(displayText.trim().replace(/\s*\n\s*/g, ' '));
    const content = '「' + quote + '」 — ' + serialize(thought);
    const tail = source.length, suffix = '\n\n' + ref + ': ' + content + (source.endsWith('\n') ? '\n' : '');
    const edits = [{ from: at, to: at, insert: ref }];
    if (at === tail) edits[0].insert += suffix;
    else edits.push({ from: tail, to: tail, insert: suffix });
    const next = source.slice(0, at) + ref + source.slice(at) + suffix;
    // A definition after an unterminated fence or comment would be swallowed.
    if (!notes(next).some(note => note.label === label)) throw conflict();
    return edits;
  }

  function find(source, label, notes = definitions) {
    if (!/^rdn-\d+$/.test(label)) return null;
    const matches = notes(source).filter(note => note.label === label);
    const note = matches[0];
    if (matches.length !== 1) return null;
    const parsed = /^「([^」]+)」 — ([\s\S]+)$/.exec(note.content.trimEnd());
    if (!parsed) return null;
    const from = note.map[0].sourceFrom + parsed[0].length - parsed[2].length;
    const end = note.map[parsed[0].split('\n').length - 1];
    const to = end.sourceFrom + parsed[0].length - end.from;
    if (source.slice(from, to) !== serialize(decode(parsed[2]))) return null;
    // A hand-edited or shared footnote must never lose a second reference.
    const ref = '[^' + label + ']';
    const positions = Array.from(source.matchAll(/\[\^rdn-\d+\]/gi)).filter(m => m[0].toLowerCase() === ref);
    const start = note.map[0].sourceFrom - ref.length - 4;
    let removal = null;
    if (positions.length === 2 && positions[1].index === start + 2 && positions[0].index + ref.length <= start &&
        source.slice(start, note.map[0].sourceFrom) === '\n\n' + ref + ': ' &&
        (to === source.length || source[to] === '\n')) {
      const first = positions[0].index;
      const tail = to + (source[to] === '\n' && source[start - 1] === '\n' ? 1 : 0);
      removal = [{ from: first, to: first + ref.length, insert: '' }, { from: start, to: tail, insert: '' }];
    }
    return { from, to, quote: decode(parsed[1]), thought: decode(parsed[2]), removal };
  }

  function revise(note, thought) {
    if (!thought.trim()) throw conflict();
    return [{ from: note.from, to: note.to, insert: serialize(thought) }];
  }

  async function commit({ tab, source, path, revision, editing, writeFile }, edits, owned) {
    const review = window.ReadMDReview;
    if (!owned() || !review || getCurrentDocumentText() !== source) throw conflict();
    if (editing) {
      const stamp = await review.captureManualRange(0, source.length, tab, { allowDraft: true });
      if (!owned() || stamp.content !== source) throw conflict();
      const next = edits.reduceRight((s, e) => s.slice(0, e.from) + e.insert + s.slice(e.to), source);
      await review.applyManualRange(next, stamp, tab, owned, { edits, preserveSelection: true, userEvent: 'input.note' });
      return;
    }
    const snapshot = await review.applyReaderEdits(tab, source, edits, owned);
    if (getActiveTab() !== tab || state.editing) return;
    const reader = { tab, path, revision, content: tab.content, generation: snapshot.generation };
    if (writeFile && snapshot.content === review.lf(tab.content)) {
      const saved = await window.ReadMDTask.run('document-save', () => saveEditOnce({ reader }));
      if (saved) return;
    }
    if (getActiveTab() === tab && !state.editing) await renderActiveTab({ restoreScroll: true });
    window.ReadMDRecovery?.schedule();
  }

  return Object.freeze({ create, find, revise, commit });
});
