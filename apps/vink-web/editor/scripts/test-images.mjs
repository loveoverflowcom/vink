// Transactions of waiting pictures (`src/images/slots.ts`, #1219) on CodeMirror's real state and
// history, without a page: order, undo, spacing, spelling, and what a paste offers.

import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { build } from 'esbuild';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const spellings = JSON.parse(readFileSync(resolve(root, '../../../packages/markdown-text/fixtures/media-references.json'), 'utf8'));
const tempDir = mkdtempSync(join(tmpdir(), 'vink-image-slots-'));

try {
  const outfile = join(tempDir, 'bundle.mjs');
  await build({
    absWorkingDir: root,
    stdin: {
      contents: `
        export * from './src/images/slots.ts';
        export { pasted } from './src/images.ts';
        export { extractFirstH1, formatEdit, imageAlt, markdownExtension } from './src/markdown.ts';
        export { syntaxTree } from '@codemirror/language';
        export { EditorState } from '@codemirror/state';
        export { history, undo, redo, undoDepth, redoDepth } from '@codemirror/commands';
      `,
      resolveDir: root,
      loader: 'ts',
    },
    bundle: true, format: 'esm', platform: 'neutral', mainFields: ['module', 'main'], outfile,
  });
  const cm = await import(pathToFileURL(outfile).href);

  const uuid = (id) => `019b8000-0000-7000-8000-${String(id).padStart(12, '0')}`;
  const image = (id, alt = '') => `![${alt}](vink-media:${uuid(id)})`;

  /** One surface: `|` in the text is the caret. */
  class Surface {
    constructor(text) {
      const caret = text.indexOf('|');
      this.state = cm.EditorState.create({ doc: text.replace('|', ''), selection: { anchor: Math.max(caret, 0) },
        extensions: [cm.history(), cm.markdownExtension[0], cm.slotState] });
      this.events = [];
      this.last = 0;
    }
    get text() { return this.state.doc.toString(); }
    get marked() { const { head } = this.state.selection.main; return `${this.text.slice(0, head)}|${this.text.slice(head)}`; }
    get waiting() { return this.state.field(cm.slotField).map(({ id }) => id); }
    apply(spec) {
      const before = this.state;
      this.state = this.state.update(spec).state;
      const was = before.field(cm.slotField).map(({ id }) => id);
      this.events.push(...this.waiting.filter((id) => !was.includes(id)).map((id) => `+${id}`),
        ...was.filter((id) => !this.waiting.includes(id)).map((id) => `-${id}`));
    }
    paste(count, at = this.state.selection.main.head) {
      const ids = Array.from({ length: count }, () => ++this.last);
      const pos = cm.standing(this.state, at);
      this.apply({ effects: cm.addSlots.of(ids.map((id) => ({ id, pos }))), annotations: cm.ownStep, userEvent: 'input.paste' });
      return ids;
    }
    type(insert, at = this.state.selection.main.head) {
      const caret = at === this.state.selection.main.head;
      this.apply({ changes: { from: at, insert }, ...(caret && { selection: { anchor: at + insert.length } }), userEvent: 'input.type' });
    }
    land(id, alt = '') {
      const landed = cm.landing(this.state, id, uuid(id), alt);
      if (!landed) return false;
      this.apply(landed.spec);
      assert.equal(this.text.slice(landed.from, landed.to), cm.reference(alt, uuid(id)));
      return true;
    }
    undo() { return cm.undo({ state: this.state, dispatch: (tr) => { this.follow(tr); } }); }
    redo() { return cm.redo({ state: this.state, dispatch: (tr) => { this.follow(tr); } }); }
    follow(tr) { const was = this.waiting; this.state = tr.state;
      this.events.push(...this.waiting.filter((id) => !was.includes(id)).map((id) => `+${id}`),
        ...was.filter((id) => !this.waiting.includes(id)).map((id) => `-${id}`)); }
  }
  const ids = (text) => [...text.matchAll(/vink-media:[0-9a-f-]{24}(\d{12})/g)].map(([, id]) => Number(id));
  const orders = [[1, 2, 3], [1, 3, 2], [2, 1, 3], [2, 3, 1], [3, 1, 2], [3, 2, 1]];

  // AC-02: every arrival order, at every kind of place, gives the same text.
  for (const [name, before, after] of [
    ['end of a stanza', 'Khổ một|\n\nKhổ hai', `Khổ một\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\n|\n\nKhổ hai`],
    ['blank line between stanzas', '# Bến cũ\n\nKhổ một\n|\nKhổ hai', `# Bến cũ\n\nKhổ một\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\n|\n\nKhổ hai`],
    ['middle of a verse', 'Mưa trên| phố', `Mưa trên\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\n| phố`],
    ['end of the work', '# Bến cũ\n\nKhổ một|', `# Bến cũ\n\nKhổ một\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\n|`],
    ['title', '# Bến cũ|\n\nKhổ một', `# Bến cũ\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\n|\n\nKhổ một`],
    ['title without a blank line below', '# Bến| cũ\nKhổ một', `# Bến| cũ\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\nKhổ một`],
  ]) {
    for (const order of orders) {
      const surface = new Surface(before);
      const plain = surface.text;
      surface.paste(3);
      assert.equal(surface.text, plain, `${name}: waiting pictures are not text`);
      for (const id of order) assert.ok(surface.land(id));
      assert.equal(surface.marked, after, `${name}, arrival ${order}`);
      // Each picture is one undo step, and the last step gives back the exact text.
      for (let i = 0; i < 3; i++) assert.ok(surface.undo());
      assert.equal(surface.text, plain, `${name}: undo restores the source`);
      for (let i = 0; i < 3; i++) assert.ok(surface.redo());
      assert.equal(surface.text, after.replace('|', ''), `${name}: redo writes the same references`);
      assert.deepEqual(surface.events.filter((event) => event[0] === '+'), ['+1', '+2', '+3'], 'redo starts no upload');
    }
  }

  // AC-02: typing goes on behind the pictures while they arrive in reverse.
  for (const order of orders) {
    const surface = new Surface('# Bến cũ\n\nKhổ một|\n\nKhổ hai');
    surface.paste(3);
    surface.type('\n\nMưa');
    surface.land(order[0]);
    surface.type(' rơi');
    surface.type('Bên kia. ', 10);
    surface.land(order[1]);
    surface.type('\nướt vai');
    surface.land(order[2]);
    assert.equal(surface.marked, `# Bến cũ\n\nBên kia. Khổ một\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}\n\nMưa rơi\nướt vai|\n\nKhổ hai`);
  }

  // CHOICE-01: one picture fails or is cancelled in the middle. The others do not wait for it.
  {
    const surface = new Surface('Khổ một|\n\nKhổ hai');
    surface.paste(3);
    surface.land(3);
    surface.land(1);
    assert.deepEqual([ids(surface.text), surface.waiting], [[1, 3], [2]]);
    surface.apply({ effects: cm.dropSlots.of([2]), annotations: cm.ownStep });
    assert.equal(surface.land(2), false, 'a late id of a cancelled picture writes nothing');
    assert.deepEqual([ids(surface.text), surface.waiting], [[1, 3], []]);
    // Undoing the cancel brings the picture back to its own place, not to the end.
    assert.ok(surface.undo());
    assert.deepEqual(surface.waiting, [2]);
    surface.land(2);
    assert.deepEqual(ids(surface.text), [1, 2, 3]);
  }

  // Undoing one arrival or one cancel while others wait keeps the others and their order.
  {
    const surface = new Surface('Khổ một\n|\nKhổ hai'), plain = surface.text;
    surface.paste(3);
    surface.land(1);
    assert.ok(surface.undo());
    assert.deepEqual([surface.text, surface.waiting], [plain, [2, 3]]);
    assert.ok(surface.redo());
    surface.land(3);
    surface.land(2);
    assert.deepEqual(ids(surface.text), [1, 2, 3]);
    const again = new Surface('Khổ một|');
    again.paste(3);
    again.apply({ effects: cm.dropSlots.of([1]), annotations: cm.ownStep });
    assert.ok(again.undo());
    assert.deepEqual(again.waiting, [1, 2, 3]);
  }

  // AC-03: undo withdraws a waiting paste, keeps later words out of it, and a late id is ignored.
  {
    const surface = new Surface('Khổ một|');
    surface.type(' mưa');
    surface.paste(2);
    surface.type(' rơi');
    assert.ok(surface.undo());
    assert.deepEqual([surface.text, surface.waiting], ['Khổ một mưa', [1, 2]]);
    assert.ok(surface.undo());
    assert.deepEqual([surface.text, surface.waiting], ['Khổ một mưa', []]);
    assert.equal(surface.land(1), false);
    assert.ok(surface.redo());
    assert.deepEqual([surface.text, surface.waiting, surface.events], ['Khổ một mưa', [1, 2], ['+1', '+2', '-1', '-2', '+1', '+2']]);
    // Words that redo still holds survive a picture that arrives now.
    surface.land(2);
    assert.equal(cm.redoDepth(surface.state), 1);
    assert.ok(surface.redo());
    assert.ok(surface.text.includes(' rơi'));
    assert.deepEqual([ids(surface.text), surface.waiting], [[2], [1]]);
  }

  // AC-03: deleting the words around a picture deletes it, formatting them does not.
  {
    const surface = new Surface('Mưa trên| phố cũ');
    surface.paste(1);
    const at = surface.state.field(cm.slotField)[0].pos;
    const edit = cm.formatEdit(surface.text, 0, surface.text.length, 'bold');
    surface.apply({ changes: { from: edit.from, to: edit.to, insert: edit.insert }, userEvent: 'input.format' });
    assert.deepEqual(surface.state.field(cm.slotField), [{ id: 1, pos: at + 2 }]);
    assert.ok(surface.undo());
    assert.deepEqual(surface.state.field(cm.slotField), [{ id: 1, pos: at }]);
    surface.apply({ changes: { from: 4, to: 12 }, userEvent: 'delete.selection' });
    assert.deepEqual(surface.waiting, []);
    assert.ok(surface.undo());
    assert.deepEqual([surface.text, surface.state.field(cm.slotField)], ['Mưa trên phố cũ', [{ id: 1, pos: at }]]);
    surface.apply({ changes: { from: 0, to: surface.text.length, insert: 'Khác' }, userEvent: 'input.type' });
    assert.deepEqual(surface.waiting, [], 'replacing the whole text leaves no picture behind');
  }

  // Syntax around the picture stays whole.
  for (const [before, after] of [
    ['Mưa **trên| phố** cũ', `Mưa **trên| phố**\n\n${image(1)}\n\n cũ`],
    ['Xem [bến| cũ](https://vink.test) nhé', `Xem [bến| cũ](https://vink.test)\n\n${image(1)}\n\n nhé`],
    ['```\nmã| ví dụ\n```\n\nKhổ', `\`\`\`\nmã| ví dụ\n\`\`\`\n\n${image(1)}\n\nKhổ`],
    ['Khổ\n\n```\nmã| chưa đóng', `Khổ\n\n${image(1)}\n\n\`\`\`\nmã| chưa đóng`],
    ['Bến| cũ\n===\n\nKhổ', `Bến| cũ\n===\n\n${image(1)}\n\nKhổ`],
    ['- Anh| đi?\n- Ừ.', `- Anh| đi?\n\n${image(1)}\n\n- Ừ.`],
    ['> Đề| từ\n> hai\n\nKhổ', `> Đề| từ\n\n${image(1)}\n\n> hai\n\nKhổ`],
    // The second verse is indented. A blank line above it would turn it into code.
    ['Dòng một|\n    dòng hai thụt', `Dòng một\n${image(1)}|\n    dòng hai thụt`],
    // Only an H1 that opens the work is its title, so no picture stands above it.
    ['|# Bến cũ', `|# Bến cũ\n\n${image(1)}`],
    ['|\n\nBến cũ\n===\nKhổ', `|\n\nBến cũ\n===\n\n${image(1)}\n\nKhổ`],
    ['|## Phần một', `${image(1)}\n\n|## Phần một`],
  ]) {
    const surface = new Surface(before), title = cm.extractFirstH1(surface.text);
    surface.paste(1);
    assert.ok(surface.land(1));
    assert.equal(surface.marked, after);
    assert.equal(cm.extractFirstH1(surface.text), title, 'the title is the same');
  }

  // AC-04: pictures pasted into an empty work go under the title that is written after them.
  for (const order of orders) {
    const surface = new Surface('|');
    surface.paste(3);
    surface.type('# Mưa');
    surface.land(order[0]);
    surface.type(' đầu');
    surface.land(order[1]);
    surface.type(' mùa');
    surface.land(order[2]);
    assert.equal(surface.marked, `# Mưa đầu mùa|\n\n${image(1)}\n\n${image(2)}\n\n${image(3)}`);
  }

  // Random edits against random arrivals: no word is lost or doubled, no picture changes places.
  let seed = 1219;
  const pick = (n) => Math.floor((seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32 * n);
  for (let round = 0; round < 400; round++) {
    const source = '# Bến cũ\n\nKhổ một dòng đầu\nkhổ một dòng sau\n\nKhổ hai dòng đầu\n  dòng thụt';
    const at = [8, 26, 43, 44, 61, source.length][pick(6)];
    const surface = new Surface(`${source.slice(0, at)}|${source.slice(at)}`);
    const arrivals = surface.paste(2 + pick(3)).sort(() => pick(3) - 1);
    let typed = 0;
    while (arrivals.length) {
      if (pick(2)) assert.ok(surface.land(arrivals.pop()));
      else {
        const slots = surface.state.field(cm.slotField);
        const place = pick(2) ? surface.state.selection.main.head : slots[pick(slots.length)]?.pos ?? 0;
        surface.type(String.fromCodePoint(0x1ea0 + typed++), place);
      }
    }
    const found = ids(surface.text);
    assert.deepEqual(found, [...found].sort((a, b) => a - b), `round ${round} keeps the order: ${surface.text}`);
    assert.equal(found.length, surface.last);
    const words = surface.text.replace(/!\[\]\(vink-media:[^)]*\)/g, '').replace(/[\n\u1ea0-\u1eff]/g, '');
    assert.equal(words, source.replace(/[\n\u1ea0-\u1eff]/g, ''), `round ${round} keeps every word`);
    assert.equal([...surface.text].filter((char) => char >= '\u1ea0' && char <= '\u1eff').length,
      typed + [...source].filter((char) => char >= '\u1ea0' && char <= '\u1eff').length);
  }

  // Descriptions stay literal words inside exactly one reference.
  const images = (source) => {
    const state = cm.EditorState.create({ doc: source, extensions: [cm.markdownExtension[0]] });
    const found = [];
    cm.syntaxTree(state).iterate({ enter: ({ node }) => {
      if (node.name === 'Image') found.push({ asset: cm.assetOf(state, node), alt: cm.imageAlt(state, node), from: node.from, to: node.to });
    } });
    return found;
  };
  for (const alt of ['', 'Bến sông lúc sớm', 'Dấu [ngoặc] và ](x) lạ', '*đậm* _nghiêng_ `mã` \\', '<b>&amp; &#45; !', '![a](b)', 'Đêm e\u0301m', '  hai\n dòng ']) {
    const source = `Mưa ${cm.reference(alt, uuid(7))} rơi`;
    assert.deepEqual(images(source), [{ asset: uuid(7), alt: alt.replace(/\s+/g, ' ').trim(), from: 4, to: source.length - 4 }], alt);
  }
  assert.throws(() => cm.reference('', 'blob:https://vink.test/1'));
  assert.throws(() => cm.reference('', uuid(7).toUpperCase()));
  // The Editor never draws a reference the App would not link.
  for (const { name, source, ids: linked } of spellings) {
    for (const { asset } of images(source)) assert.ok(asset === null || linked.includes(asset), name);
  }

  // AC-01: which pastes carry pictures, and which words come with them.
  const clipboard = (files, data = {}) => ({ files, getData: (type) => data[type] ?? '' });
  const file = (name, type = 'image/png') => new File(['x'], name, { type });
  const words = (found) => found && [found.files.length, found.text];
  for (const [name, data, expected] of [
    ['plain words', clipboard([], { 'text/plain': 'Mưa' }), null],
    ['Google Docs with a remote picture', clipboard([], { 'text/plain': 'Mưa', 'text/html': '<p>Mưa<img src="https://x.test/a.png"></p>' }), null],
    ['Word words with their own snapshot', clipboard([file('image.png')], { 'text/plain': 'Mưa', 'text/html': '<p class=MsoNormal>Mưa</p>' }), null],
    ['another kind of file', clipboard([file('a.pdf', 'application/pdf')], { 'text/plain': 'a.pdf' }), null],
    ['a screenshot', clipboard([file('image.png')]), [1, '']],
    ['a picture copied in a browser', clipboard([file('image.png')], { 'text/html': '<img src="https://x.test/a.png">' }), [1, '']],
    ['files copied in a file manager', clipboard([file('bến.png'), file('b.jpg', 'image/jpeg')], { 'text/plain': 'bến.png\n/home/an/b.jpg' }), [2, '']],
    ['words and a picture', clipboard([file('image.png')], { 'text/plain': 'Mưa\nrơi', 'text/html': '<p>Mưa</p><img src="file:///a.png"><p>rơi</p>' }), [1, 'Mưa\nrơi']],
    ['a picture beside a document', clipboard([file('a.png'), file('b.pdf', 'application/pdf')], { 'text/plain': 'a.png\nb.pdf' }), [1, '']],
  ]) assert.deepEqual(words(cm.pasted(data)), expected, name);

  console.log(`vink-editor image checks: ok (${orders.length} arrival orders, 400 random rounds, ${spellings.length} spellings)`);
} finally {
  rmSync(tempDir, { recursive: true, force: true });
}
