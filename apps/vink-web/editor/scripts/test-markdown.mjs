// Differential and regression checks for the CommonMark 0.31.2 AST module (`src/markdown.ts`).
// Runs all 30 shared title-authority fixtures plus outline, negative, command/undo and 200k-char cases.

import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { build } from 'esbuild';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const fixturePath = resolve(root, '../../../services/vink-app/tests/fixtures/title-authority/markdown.json');
const renderPath = resolve(root, '../../../services/vink-app/tests/fixtures/title-authority/render.json');
const tempDir = mkdtempSync(join(tmpdir(), 'vink-md-test-'));

try {
  const outFile = join(tempDir, 'bundle.mjs');
  await build({
    absWorkingDir: root,
    stdin: {
      contents: `
        export * from './src/markdown.ts';
        export * from './src/structure.ts';
        export { literalQuery } from './src/search.ts';
        export { syntaxTree } from '@codemirror/language';
        export { EditorState, EditorSelection } from '@codemirror/state';
        export { history, undo, redo } from '@codemirror/commands';
      `,
      resolveDir: root,
      loader: 'ts',
    },
    bundle: true,
    format: 'esm',
    platform: 'neutral',
    mainFields: ['module', 'main'],
    outfile: outFile,
  });

  const md = await import(pathToFileURL(outFile).href);
  const { EditorState } = md;
  const cases = JSON.parse(readFileSync(fixturePath, 'utf8'));
  assert.ok(cases.length >= 30, `expected >= 30 corpus cases, got ${cases.length}`);

  for (const c of cases) {
    const first = md.extractFirstH1(c.source);
    assert.equal(first, c.expected_projection, `extractFirstH1 mismatch for ${c.id}`);

    const state = EditorState.create({
      doc: c.source,
      extensions: [md.markdownExtension[0]],
    });
    const outline = md.extractOutline(state, 1, 200);
    assert.equal(outline.status, 'ready', `full parse ready for ${c.id}`);
    // The historical first-H1 witness above includes nested and late headings. r4 excludes them.
    const notLeading = ['after-deleting-first', 'indent-four-code', 'nested-quote-first', 'nested-list-first',
      'fenced-backticks', 'fenced-tildes', 'html-block'];
    assert.equal(outline.title, notLeading.includes(c.id) ? '' : c.expected_projection, `outline title mismatch for ${c.id}`);
  }

  for (const [source, title] of [
    ['# <https://x.vn> &eacute;', 'https://x.vn é'],
    ['# Mục ` chữ ` hai', 'Mục chữ hai'],
  ]) {
    const state = EditorState.create({doc: source, extensions: [md.markdownExtension[0]]});
    assert.equal(md.extractOutline(state, 1).title, title);
  }

  // Grammar witnesses also rendered by Leptos SSR and exercised against the browser.
  const renderCases = JSON.parse(readFileSync(renderPath, 'utf8')).filter(c => c.format === 'markdown');
  for (const c of renderCases) {
    const state = EditorState.create({ doc: c.source, extensions: [md.markdownExtension[0]] });
    const names = new Set();
    md.syntaxTree(state).iterate({ enter: node => names.add(node.name) });
    for (const name of c.editor_nodes) assert.ok(names.has(name), `${c.id}: ${name}`);
    for (const extension of ['Table', 'Strikethrough', 'Task', 'InlineMath']) {
      assert.ok(!names.has(extension), `${c.id}: unexpected ${extension}`);
    }
    assert.equal(md.extractFirstH1(c.source), c.title, c.id);
    assert.equal(state.doc.toString(), c.source, c.id);
  }

  // A pressed state describes the whole selected CommonMark content, not marker-shaped text.
  for (const [source, anchor, head, expected] of [
    ['**mưa**', 2, 5, 1], ['**mưa**', 4, 4, 1], ['**mưa** plain', 2, 10, 0],
    ['***x***', 3, 4, 3], ['**a *b* c**', 6, 5, 3],
    ['`**x**`', 3, 4, 0], ['\\*x\\*', 2, 3, 0], ['*x*', 1, 2, 2],
  ]) assert.equal(md.commentFormatState(source, anchor, head), expected, JSON.stringify({source, anchor, head}));

  // The native and CodeMirror paths consume the same transformation, including Unicode and lines.
  for (const [source, anchor, head, kind, expected] of [
    ['Việt', 0, 4, 'bold', '**Việt**'],
    ['**Việt**', 2, 6, 'bold', 'Việt'],
    ['mưa', 0, 3, 'link', '[mưa]()'],
    ['a\nb', 0, 3, 'quote', '> a\n> b'],
    ['\na', 0, 0, 'list', '- \na'],
  ]) {
    const e = md.formatEdit(source, anchor, head, kind);
    assert.equal(source.slice(0, e.from) + e.insert + source.slice(e.to), expected, kind);
  }

  // Comment toggles preserve UTF-16 positions and never splice ambiguous nested syntax.
  for (const [source, anchor, head, kind, expected, expectedAnchor, expectedHead] of [
    ['**mưa**', 3, 3, 'bold', 'mưa', 1, 1],
    ['**mưa**', 2, 5, 'bold', 'mưa', 0, 3],
    ['**mưa**', 7, 0, 'bold', 'mưa', 3, 0],
    ['**abcd**', 3, 5, 'bold', '**a**bc**d**', 5, 7],
    ['**a b c**', 2, 3, 'bold', 'a **b c**', 0, 1],
    ['**ab** cd', 0, 9, 'bold', '**ab cd**', 2, 7],
    ['***x***', 3, 3, 'bold', '*x*', 1, 1],
    ['**a *bc* d**', 5, 7, 'bold', '**a** *bc* **d**', 7, 9],
    ['*abcd*', 2, 4, 'italic', '*a*bc*d*', 3, 5],
    ['**👩‍💻mưa**', 7, 7, 'bold', '👩‍💻mưa', 5, 5],
  ]) {
    const edit = md.commentFormatEdit(source, anchor, head, kind);
    assert.ok(edit, JSON.stringify({source,anchor,head,kind}));
    assert.equal(source.slice(0,edit.from)+edit.insert+source.slice(edit.to), expected);
    assert.equal(edit.anchor, expectedAnchor);
    assert.equal(edit.head, expectedHead);
  }
  assert.equal(md.commentFormatEdit('**a *bc* d**', 5, 6, 'bold'), null, 'unsafe nested partial is not mutated');
  assert.equal(md.commentFormatEdit('**ab** cd', 3, 9, 'bold'), null, 'cross-boundary partial is not mutated');

  // A Comment partial toggle is one reversible CodeMirror transaction.
  {
    let state = EditorState.create({doc:'**abcd**', selection:{anchor:3, head:5}, extensions:[md.history()]});
    const edit = md.commentFormatEdit(state.doc.toString(), 3, 5, 'bold');
    state = state.update({changes:{from:edit.from, to:edit.to, insert:edit.insert},
      selection:{anchor:edit.anchor, head:edit.head}, userEvent:'input.format'}).state;
    assert.equal(state.doc.toString(), '**a**bc**d**');
    const target = {get state() {return state;}, dispatch(tr) {state = tr.state;}};
    assert.equal(md.undo(target), true);
    assert.equal(state.doc.toString(), '**abcd**');
    assert.equal(md.redo(target), true);
    assert.equal(state.doc.toString(), '**a**bc**d**');
  }
  assert.equal(md.commentFormatState('**a** *bc* **d**', 7, 9) & 2, 2,
    'nested italic remains active after removing bold');

  // Exercise the shared command with a real state/history. Browser tests cover DOM focus.
  for (const kind of ['bold', 'italic', 'link']) {
    const word = 'Vie\u0323\u0302t';
    let state = EditorState.create({ doc: word, selection: { anchor: 0, head: word.length },
      extensions: [md.history()] });
    const target = {
      get state() { return state; },
      dispatch(spec) { state = state.update(spec).state; },
      focus() {},
    };
    assert.equal(md.applyInlineFormat(target, kind), true);
    const expected = kind === 'link' ? '[' + word + ']()' : (kind === 'bold' ? '**' : '*') + word + (kind === 'bold' ? '**' : '*');
    assert.equal(state.doc.toString(), expected);
    // History commands dispatch a Transaction, as EditorView.dispatch does.
    const commandTarget = { get state() { return state; }, dispatch(tr) { state = tr.state; } };
    assert.equal(md.undo(commandTarget), true);
    assert.equal(state.doc.toString(), word);
    assert.equal(md.redo(commandTarget), true);
    assert.equal(state.doc.toString(), expected);
    target.composing = true;
    assert.equal(md.applyInlineFormat(target, kind), false);
    assert.equal(state.doc.toString(), expected);
  }

  // A replacement must span an entire accented letter in both NFC and NFD.
  {
    const state = EditorState.create({doc: 'a á a\u0301'});
    const matches = query => Array.from(md.literalQuery(query, '').getCursor(state), ({from, to}) => [from, to]);
    assert.deepEqual(matches('a'), [[0, 1]]);
    assert.deepEqual(matches('Á'), [[2, 3], [4, 6]]);
    assert.deepEqual(matches('\u0301'), []);
  }

  // Document commands and toolbar feedback must agree even when no text is selected.
  const emphasis = (doc, anchor, head, kind = 'bold') => {
    let state = EditorState.create({doc, selection: {anchor, head},
      extensions: [md.markdownExtension[0], md.history()]});
    const target = {
      get state() { return state; },
      dispatch(spec) { state = state.update(spec).state; },
      focus() {},
    };
    const applied = md.applyInlineFormat(target, kind);
    const result = {applied, source: state.doc.toString(), selection: state.selection.main, bits: md.documentFormatState(state)};
    if (applied) {
      assert.ok(md.undo({state, dispatch(tr) { state = tr.state; }}));
      assert.equal(state.doc.toString(), doc);
      assert.equal(state.selection.main.anchor, anchor);
      assert.equal(state.selection.main.head, head);
    }
    return result;
  };
  for (const word of ['Việt', 'Việt'.normalize('NFD')]) {
    const text = '👩‍💻 ' + word + '-Nam';
    const at = text.indexOf(word) + 2;
    const added = emphasis(text, at, at);
    assert.equal(added.source, '👩‍💻 **' + word + '**-Nam');
    assert.equal(added.selection.head, at + 2);
    assert.equal(added.bits, md.FORMAT_BOLD);
    const removed = emphasis(added.source, at + 2, at + 2);
    assert.equal(removed.source, text);
    assert.equal(removed.selection.head, at);
    assert.equal(removed.bits, 0);
  }
  assert.equal(emphasis('**xin chào**', 5, 5).source, 'xin chào');
  assert.equal(emphasis('***mưa***', 4, 4).source, '*mưa*');
  assert.equal(emphasis('  câu thơ  \n', 12, 0, 'italic').source, '  *câu thơ*  \n');
  assert.equal(emphasis('**a b c**', 2, 3).source, 'a **b c**');
  assert.equal(emphasis('Mưa ', 4, 4).source, 'Mưa ****');
  for (const [before, after] of [
    ['  dòng một  \n\n  dòng hai\n', '  **dòng một**  \n\n  **dòng hai**\n'],
    ['# Tên\n\n- Một\n- Hai\n\n> Ba', '# **Tên**\n\n- **Một**\n- **Hai**\n\n> **Ba**'],
    ['một\nhai', '**một**\n**hai**'],
  ]) {
    const edit = emphasis(before, before.length, 0);
    assert.equal(edit.source, after);
    assert.ok(edit.bits & md.FORMAT_BOLD);
    assert.ok(edit.selection.anchor > edit.selection.head);
    assert.equal(emphasis(after, edit.selection.anchor, edit.selection.head).source, before);
  }
  for (const [text, start, end] of [['  \n', 0, 3], ['`mưa`', 2, 2], ['[x](https://vink.vn)', 9, 9],
    ['```\nchữ\n```', 5, 5], ['**ab** cd', 3, 9]]) {
    assert.equal(emphasis(text, start, end).applied, false, 'leave ambiguous or protected syntax intact');
  }

  // Both edges of a destination are still inside its delimiters.
  for (const kind of ['bold', 'italic']) {
    for (const link of ['[x](https://vink.vn)', '<https://vink.vn>', 'mưa <img src="https://vink.vn">']) {
      for (const at of [link.indexOf('https:'), link.indexOf('.vn') + 3]) {
        assert.equal(emphasis(link, at, at, kind).applied, false, `${kind} at ${at} in ${link}`);
      }
    }
    assert.equal(emphasis('[x]()', 4, 4, kind).applied, false);
    assert.equal(emphasis('![x]()', 5, 5, kind).applied, false);
    assert.equal(emphasis('[x][ref]', 5, 5, kind).applied, false);
    assert.equal(emphasis('    mã', 6, 6, kind).applied, false);
  }
  assert.equal(emphasis('[x](https://vink.vn)', 1, 2).source, '[**x**](https://vink.vn)');

  // Duplicate heading labels keep distinct offsets; fences/escaped/HTML are excluded.
  const docSource = [
    '# Tên đầu',
    '',
    '## Mục trùng',
    'Đoạn một.',
    '',
    '```md',
    '# Heading trong code fence',
    '## Mục giả',
    '```',
    '',
    '\\# Không phải heading',
    '<h1>HTML heading</h1>',
    '',
    '## Mục trùng',
    '### Mục con `mã` &amp; *nghiêng*',
    '',
    'Tiêu đề Setext',
    '---',
  ].join('\n');

  const state = EditorState.create({
    doc: docSource,
    extensions: [md.markdownExtension[0]],
  });
  const outline = md.extractOutline(state, 7, 200);
  assert.equal(outline.generation, 7);
  assert.equal(outline.title, 'Tên đầu');
  assert.deepEqual(
    outline.items.map((i) => ({ level: i.level, title: i.title, isTitle: i.isTitle })),
    [
      { level: 1, title: 'Tên đầu', isTitle: true },
      { level: 2, title: 'Mục trùng', isTitle: false },
      { level: 2, title: 'Mục trùng', isTitle: false },
      { level: 3, title: 'Mục con mã & nghiêng', isTitle: false },
      { level: 2, title: 'Tiêu đề Setext', isTitle: false },
    ],
  );
  assert.notEqual(outline.items[1].from, outline.items[2].from);
  assert.equal(md.activeHeadingFrom(outline.items, 0), outline.items[0].from);
  assert.equal(md.activeHeadingFrom(outline.items, outline.items[3].from + 4), outline.items[3].from);

  // Document format bitmask tracks bold, italic, heading and link at caret.
  {
    const fmtSource = '# Tiêu đề\n\n**đậm** *nghiêng* [link](https://vink.vn)';
    const fmtState = (anchor) => EditorState.create({
      doc: fmtSource,
      selection: { anchor },
      extensions: [md.markdownExtension[0]],
    });
    assert.equal(md.documentFormatState(fmtState(4)) & md.FORMAT_HEADING, md.FORMAT_HEADING);
    assert.equal(md.documentFormatState(fmtState(14)) & md.FORMAT_BOLD, md.FORMAT_BOLD);
    assert.equal(md.documentFormatState(fmtState(21)) & md.FORMAT_ITALIC, md.FORMAT_ITALIC);
    assert.equal(md.documentFormatState(fmtState(31)) & md.FORMAT_LINK, md.FORMAT_LINK);
    assert.equal(md.documentFormatState(fmtState(18)), 0);
  }

  function manuscript(doc, anchor = 0, head = anchor) {
    return {
      state: EditorState.create({doc, selection: {anchor, head}, extensions: [md.markdownExtension[0], md.history()]}),
      dispatch(tr) { this.state = tr.state ?? this.state.update(tr).state; },
      focus() {},
    };
  }
  function roundtrip(view, op, expected) {
    const source = view.state.doc.toString();
    assert.equal(op(), true);
    assert.equal(view.state.doc.toString(), expected);
    const target = {state: view.state, dispatch: tr => { view.state = tr.state; }};
    assert.ok(md.undo(target));
    assert.equal(view.state.doc.toString(), source);
    assert.ok(md.redo({...target, state: view.state}));
    assert.equal(view.state.doc.toString(), expected);
  }
  {
    const a = '## Sông\nDòng một  \nDòng hai\n\n### Con\n![ảnh](vink:123) [bến](/x)';
    const b = '## Núi\nBốn từ ở đây';
    const doc = '# Tên\n\n' + a + '\n\n' + b;
    const view = manuscript(doc);
    const snap = md.extractOutline(view.state, 9);
    assert.equal(snap.items[1].words, 6);
    assert.equal(snap.words, 10);
    assert.equal(md.planStructure(view.state, 'before', 7, String(doc.indexOf('###'))), null);
    assert.equal(md.planStructure(view.state, 'down', 0, ''), null);
    roundtrip(view, () => md.changeStructure(view, 'down', 7, ''), '# Tên\n\n' + b + '\n\n' + a);
    const empty = manuscript('');
    roundtrip(empty, () => md.changeStructure(empty, 'append', 0, 'Bến'), '## Bến');
    assert.equal(md.planStructure(empty.state, 'rename', 0, '   '), null);
    roundtrip(empty, () => md.changeStructure(empty, 'child', 0, 'Sóng'), '## Bến\n\n### Sóng');
    roundtrip(empty, () => md.changeStructure(empty, 'rename', 0, 'Bờ'), '## Bờ\n\n### Sóng');
    assert.equal(md.planStructure(manuscript('~~~\nchưa đóng').state, 'append', 0, 'Hết'), null);
    const mixed = manuscript('Tên\n===\n\n## Bến\nDòng', 0, 19);
    assert.equal(md.extractOutline(mixed.state, 1).lineLevel, 7);
    roundtrip(mixed, () => md.applyHeading(mixed, 3), '### Tên\n\n### Bến\n### Dòng');
    const ime = manuscript('gõ');
    ime.composing = true;
    assert.equal(md.applyHeading(ime, 2), false);
    assert.equal(md.changeStructure(ime, 'append', 0, 'A'), false);
  }

  {
    const image = '![Bờ sông](vink-media:019b8000-0000-7000-8000-00000000dead)';
    const first = '## Bến\n\nDẫn';
    const branch = '### Trùng\n\n' + image + '\n\n#### Sâu\n\nHai  \ndòng.';
    const next = '## Bến\n\nCâu mở.';
    const last = '### Trùng\n\n[Cuối](/tac-pham/1)';
    const join = (...parts) => parts.join('\n\n');
    const source = join(first,branch,next,last);
    const from = source.indexOf('### Trùng');
    const destination = source.lastIndexOf('### Trùng');
    const moved = join(first,next,branch,last);
    for (const [action, value] of [['down',''], ['before',String(destination)]]) {
      const doc = manuscript(source);
      roundtrip(doc, () => md.changeStructure(doc,action,from,value), moved);
    }
    const doc = manuscript(source);
    roundtrip(doc, () => md.changeStructure(doc,'after',0,String(source.indexOf(next))),
      join(next,last,first,branch));
    assert.equal(md.planStructure(manuscript(source).state,'before',0,String(destination)),null);
    const quote = manuscript('> # Trong trích dẫn\n\n# Chỉ là đề mục');
    const snap = md.extractOutline(quote.state,7);
    assert.equal(snap.title,'');
    assert.ok(snap.items.every(item => !item.isTitle));
    assert.equal(md.planStructure(quote.state,'down',snap.items[0].from,''),null);
    const late = manuscript('## A\n\n# Muộn');
    assert.equal(md.planStructure(late.state, 'up', 6, ''), null, 'move cannot turn a late H1 into the work title');
    const named = manuscript('## Mở');
    roundtrip(named, () => md.changeStructure(named,'title',0,'Gió *nhẹ*'), '# Gió \\*nhẹ\\*\n\n## Mở');
    assert.equal(md.extractOutline(named.state,2).title,'Gió *nhẹ*');
  }

  // 200,000-character document remains bounded and preserves first H1.
  const start = '# Tiêu đề đầu dài\n\n';
  const end = '\n\n## Kết thúc\n';
  const filler = 'Đoạn văn tiếng Việt giữ nguyên dấu. ';
  const count = 200_000 - [...(start + end)].length;
  const huge = start + filler.repeat(Math.ceil(count / filler.length)).slice(0, count) + end;
  assert.equal([...huge].length, 200_000);
  const hugeState = EditorState.create({
    doc: huge,
    extensions: [md.markdownExtension[0]],
  });
  const hugeOutline = md.extractOutline(hugeState, 9, 250);
  assert.equal(hugeOutline.title, 'Tiêu đề đầu dài');
  assert.equal(hugeOutline.status, 'ready');
  assert.equal(hugeOutline.items.at(-1)?.title, 'Kết thúc');

  const long = manuscript('## Bắt đầu\n' + huge.slice(start.length));
  const before = performance.now();
  const plan = md.planStructure(long.state, 'down', 0, '');
  assert.ok(plan && plan.changes.insert.startsWith('## Kết thúc\n'));
  console.log('200k move (ms)', Math.round(performance.now() - before));
  console.log(`vink-editor markdown checks: ok (${cases.length} title + ${renderCases.length} render corpus + outline + 200k doc)`);
} finally {
  rmSync(tempDir, { recursive: true, force: true });
}
