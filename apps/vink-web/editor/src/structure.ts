import { isolateHistory } from '@codemirror/commands';
import { EditorSelection, type EditorState } from '@codemirror/state';
import type { EditorView } from '@codemirror/view';
import { extractOutline } from './markdown';

// Source offsets refer to one immutable CodeMirror generation. A nested quote/list heading
// is navigable, but belongs to its enclosing block and cannot split a chapter.
export function planStructure(state: EditorState, action: string, from: number, value: string) {
  const snapshot = extractOutline(state, 0, 100);
  if (!snapshot.safe) return null;
  const {doc} = state;
  const roots = snapshot.items.filter(h => h.root);
  const index = roots.findIndex(h => h.from === from);
  const item = roots[index];
  const start = (i: number) => i < roots.length ? doc.lineAt(roots[i].from).from : doc.length;
  const endOf = (i: number) => {
    let j = i + 1;
    while (j < roots.length && roots[j].level > roots[i].level) ++j;
    return j;
  };

  if (['title', 'append', 'rename', 'child', 'sibling'].includes(action)) {
    const name = value.trim();
    if (!name || /[\r\n]/.test(name)) return null;
    // New names are literal, including terminal # and characters with inline syntax.
    const escaped = name.replace(/[\\#*_~&<>\[\]\x60!]/g, '\\$&');
    if (action === 'rename') {
      if (!item || name === item.title) return null;
      const insert = '#'.repeat(item.level) + ' ' + escaped;
      return {changes: {from, to: item.to, insert}, caret: from + insert.length};
    }
    let pos = doc.length;
    let level = 2;
    if (action === 'title') {
      if (snapshot.title) return null;
      pos = 0;
      level = 1;
    } else if (action !== 'append') {
      if (!item || item.isTitle) return null;
      level = item.level + Number(action === 'child');
      if (level > 6) return null;
      pos = start(endOf(index));
    }
    const before = doc.sliceString(Math.max(0, pos - 2), pos);
    const gap = !pos || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n';
    const line = gap + '#'.repeat(level) + ' ' + escaped;
    const insert = line + (pos < doc.length ? '\n\n' : '');
    return {changes: {from: pos, to: pos, insert}, caret: pos + line.length};
  }

  if (!item || item.isTitle) return null;
  const next = endOf(index);
  // A valid insertion must leave the next branch outside the moved subtree. H2 can
  // only land between whole chapters. A deeper heading may cross a chapter boundary.
  const valid = (i: number) => {
    if (i < 0 || i > roots.length || (i >= index && i <= next)) return false;
    if (i < roots.length && (roots[i].isTitle || roots[i].level > item.level)) return false;
    if (item.level > 2 && !roots.slice(0, i).some(h => !h.isTitle && h.level < item.level)) {
      if (roots.slice(0, index).some(h => !h.isTitle && h.level < item.level)) return false;
    }
    return true;
  };
  let dest: number;
  if (action === 'up' || action === 'down') {
    const step = action === 'up' ? -1 : 1;
    dest = step < 0 ? index - 1 : next + 1;
    while (dest >= 0 && dest <= roots.length && !valid(dest)) dest += step;
  } else if (action === 'before' || action === 'after') {
    dest = roots.findIndex(h => h.from === Number(value));
    if (dest < 0 || roots[dest].isTitle || (dest >= index && dest < next)) return null;
    if (action === 'after') dest = endOf(dest);
  } else return null;
  if (!valid(dest)) return null;

  const a = start(index), b = start(next), target = start(dest);
  const left = Math.min(a, target), right = Math.max(b, target);
  const mid = target < a ? a : b;
  const first = doc.sliceString(left, mid), second = doc.sliceString(mid, right);
  // Keep the boundary newlines in their slots, even when the final section has no LF.
  const gap = first.match(/\n+$/)?.[0] ?? '';
  const tail = second.match(/\n+$/)?.[0] ?? '';
  if (!gap) return null;
  const moved = second.slice(0, second.length - tail.length) + gap;
  const insert = moved + first.slice(0, first.length - gap.length) + tail;
  const changes = {from: left, to: right, insert};
  // A new neighbour may absorb a Setext heading or turn a late H1 into a work title.
  // Check the resulting tree before dispatching anything.
  const expected = roots.slice();
  const branch = expected.splice(index, next - index);
  expected.splice(dest < index ? dest : dest - branch.length, 0, ...branch);
  const result = extractOutline(state.update({changes}).state, 0, 100);
  const actual = result.items.filter(h => h.root);
  if (!result.safe || result.title !== snapshot.title || actual.length !== expected.length ||
      actual.some((h, i) => h.level !== expected[i].level || h.title !== expected[i].title ||
        h.isTitle !== expected[i].isTitle)) return null;
  return {changes, caret: left + (target < a ? 0 : moved.length) + item.from - a};
}

export function changeStructure(view: EditorView, action: string, from: number, value: string): boolean {
  if (view.composing || view.compositionStarted || view.state.readOnly) return false;
  const edit = planStructure(view.state, action, from, value);
  if (!edit) return false;
  view.dispatch({changes: edit.changes, selection: EditorSelection.cursor(edit.caret),
    annotations: isolateHistory.of('full'), userEvent: 'input.structure'});
  return true;
}
