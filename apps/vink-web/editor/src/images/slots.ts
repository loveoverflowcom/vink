// Where pictures stand while they are not text yet (WR-08, #1219). No DOM here.
//
// A waiting picture is a numbered place between two characters, kept beside the document. Autosave
// reads the document, so nothing of a waiting picture can be saved. `landing` writes the reference
// once the App has issued an id.

import { invertedEffects, isolateHistory, redoDepth } from '@codemirror/commands';
import { commonmarkLanguage } from '@codemirror/lang-markdown';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { EditorSelection, EditorState, StateEffect, StateField, Transaction, type TransactionSpec } from '@codemirror/state';
import type { SyntaxNode, Tree } from '@lezer/common';

/** Slots are kept in reading order. Several may share one position. */
export interface Slot { readonly id: number; readonly pos: number }

/** Shows pictures at their places. Undoing it withdraws them. */
export const addSlots = StateEffect.define<readonly Slot[]>({
  map: (slots, change) => slots.map(({ id, pos }) => ({ id, pos: change.mapPos(pos, -1) })),
});
/** Withdraws pictures that are still waiting. Undoing it brings them back. */
export const dropSlots = StateEffect.define<readonly number[]>();
/** One picture became text at `at`. Slots in `ahead` stay before it, the rest go on `skip` further. */
interface Landed { id: number; at: number; skip: number; ahead: readonly number[] }
const mapLanded = (value: Landed, change: { mapPos(pos: number, assoc?: number): number }) =>
  ({ ...value, at: change.mapPos(value.at, -1) });
const landSlot = StateEffect.define<Landed>({ map: mapLanded });
/** Undo of a landing. It carries what a redo needs to restore the order. */
const liftSlot = StateEffect.define<Landed>({ map: mapLanded });

const FORMAT_MARKS = /[*_`]/g;

/** A formatting command replaces a run by the same words with other marks. Keep the place in it. */
function insideReformatted(before: string, after: string, offset: number): number | null {
  if (before.replace(FORMAT_MARKS, '') !== after.replace(FORMAT_MARKS, '')) return null;
  let words = before.slice(0, offset).replace(FORMAT_MARKS, '').length;
  let index = 0;
  for (; words > 0; index++) if (!'*_`'.includes(after[index])) words--;
  return index;
}

/** Follows every slot through a transaction, or `null` where the text around it was deleted. */
function follow(slots: readonly Slot[], tr: Transaction): (Slot | null)[] {
  if (!tr.docChanged) return [...slots];
  for (const effect of tr.effects) {
    if (effect.is(liftSlot)) return slots.map(({ id, pos }) => ({ id, pos: tr.changes.mapPos(pos, -1) }));
    if (!effect.is(landSlot)) continue;
    const { at, skip, ahead } = effect.value;
    return slots.map(({ id, pos }) => ({
      id,
      pos: ahead.includes(id) ? Math.min(pos, at) : pos <= at ? at + skip : tr.changes.mapPos(pos, 1),
    }));
  }
  const length = tr.startState.doc.length;
  return slots.map(({ id, pos }) => {
    let place: number | null = tr.changes.mapPos(pos, -1);
    tr.changes.iterChanges((fromA, toA, fromB, _toB, inserted) => {
      const across = fromA < pos && pos < toA;
      const everything = fromA === 0 && toA === length && length > 0;
      if (!across && !everything) return;
      const kept = insideReformatted(tr.startState.sliceDoc(fromA, toA), inserted.toString(), pos - fromA);
      place = kept === null ? null : fromB + kept;
    });
    return place === null ? null : { id, pos: place };
  });
}

function update(slots: readonly Slot[], tr: Transaction): readonly Slot[] {
  let next = follow(slots, tr).filter((slot) => slot !== null);
  for (const effect of tr.effects) {
    if (effect.is(landSlot)) next = next.filter(({ id }) => id !== effect.value.id);
    else if (effect.is(dropSlots)) next = next.filter(({ id }) => !effect.value.includes(id));
    else if (effect.is(addSlots)) {
      for (const slot of effect.value) {
        if (next.some(({ id }) => id === slot.id)) continue;
        // Later pictures come after earlier ones at the same place, also when undo restores one.
        const turn = next.findIndex(({ id, pos }) => pos > slot.pos || (pos === slot.pos && id > slot.id));
        next.splice(turn < 0 ? next.length : turn, 0, slot);
      }
    }
  }
  return next.length === slots.length && next.every((slot, i) => slot.id === slots[i].id && slot.pos === slots[i].pos)
    ? slots : next;
}

export const slotField = StateField.define<readonly Slot[]>({ create: () => [], update });

/** History keeps the intent: undo withdraws a pasted picture, or restores a deleted one. */
const slotHistory = invertedEffects.of((tr) => {
  const before = tr.startState.field(slotField, false) ?? [];
  const added = tr.effects.flatMap((effect) => effect.is(addSlots) ? effect.value.map(({ id }) => id) : []);
  const dropped = new Set(tr.effects.flatMap((effect) => effect.is(dropSlots) ? effect.value : []));
  const followed = follow(before, tr);
  const lost = before.filter(({ id }, i) => dropped.has(id) || followed[i] === null);
  return [
    ...tr.effects.flatMap((effect) => effect.is(landSlot) ? [liftSlot.of(effect.value)]
      : effect.is(liftSlot) ? [landSlot.of(effect.value)] : []),
    ...(added.length ? [dropSlots.of(added)] : []),
    ...(lost.length ? [addSlots.of(lost)] : []),
  ];
});

export const slotState = [slotField, slotHistory];

/** One undo step of its own: neither the typing before nor the typing after joins it. */
export const ownStep = isolateHistory.of('full');

const ASSET = /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

/** The one spelling of a reference that App, Editor and Reader accept (#1216). */
export function reference(alt: string, asset: string): string {
  if (!ASSET.test(asset)) throw new Error('not an asset id');
  return `![${escapeAlt(alt)}](vink-media:${asset})`;
}

/** A description is one line of plain words. Any Markdown in it stays literal. */
export function escapeAlt(text: string): string {
  return text.replace(/\s+/g, ' ').trim().replace(/[\\`*_[\]<>&!]/g, '\\$&');
}

/** The id of a reference whose destination has the accepted spelling, else `null`. */
export function assetOf(state: EditorState, node: SyntaxNode): string | null {
  const url = node.name === 'Image' ? node.getChild('URL') : null;
  const target = url && state.sliceDoc(url.from, url.to);
  const id = target?.startsWith('vink-media:') ? target.slice(11) : '';
  return ASSET.test(id) ? id : null;
}

// A picture placed strictly inside one of these would cut it in two.
const WHOLE = /^(?:(?:ATX|Setext)Heading\d|FencedCode|CodeBlock|HTMLBlock|CommentBlock|ProcessingInstructionBlock|LinkReference|HorizontalRule|Emphasis|StrongEmphasis|Link|Image|InlineCode|Autolink|HTMLTag|Escape|Entity)$/;
const PREFIXED = /^(?:Blockquote|ListItem)$/;

/**
 * End of the H1 that opens the work, else 0. Only an opening H1 is the title, so a picture above it
 * would leave the work without one, also when the title is written after the picture.
 */
function titleEnd(tree: Tree): number {
  const opening = tree.topNode.firstChild;
  return opening && /^(?:ATX|Setext)Heading1$/.test(opening.name) ? opening.to : 0;
}

/** The nearest place at `pos` where a picture leaves the title and the syntax around it whole. */
export function standing(state: EditorState, pos: number, tree?: Tree): number {
  const parsed = tree ?? ensureSyntaxTree(state, state.doc.length, 50) ?? syntaxTree(state);
  let point = Math.max(pos, titleEnd(parsed)), prefixed = false;
  for (let node: SyntaxNode | null = parsed.resolveInner(pos, 0); node; node = node.parent) {
    if (node.from >= pos || pos >= node.to) continue;
    if (WHOLE.test(node.name)) point = node.to;
    else if (PREFIXED.test(node.name)) prefixed = true;
  }
  const line = state.doc.lineAt(point);
  if (prefixed && point > line.from) {
    const prefix = /^(?:[ \t]*(?:>|[-+*]|\d{1,9}[.)])(?=[ \t]|$))*[ \t]*/.exec(line.text)![0].length;
    return point <= line.from + prefix ? line.from : line.to;
  }
  // In front of an indented verse the picture goes above it, not into its indent.
  return state.sliceDoc(line.from, point).trim() ? point : line.from;
}

/** What must not change around a new picture: titles, sections, emphasis, links and code. */
function shape(tree: Tree, source: string, skip?: { from: number; to: number }): string {
  const seen: string[] = [];
  tree.iterate({
    enter({ name, from, to }) {
      if (skip && from >= skip.from && to <= skip.to) return false;
      if (WHOLE.test(name)) seen.push(`${name}:${source.slice(from, to).trim()}`);
      return undefined;
    },
  });
  return seen.join('\n');
}

export interface Landing { spec: TransactionSpec; from: number; to: number }

/**
 * Turns one waiting picture into a reference in a paragraph of its own. Only the line breaks that
 * separate it are added. When the caret still stands behind the picture it gets the next empty
 * paragraph, so the words typed there do not join the reference.
 */
export function landing(state: EditorState, id: number, asset: string, alt: string): Landing | null {
  const slots = state.field(slotField);
  const turn = slots.findIndex((other) => other.id === id);
  if (turn < 0) return null;
  const slot = slots[turn];
  const text = reference(alt, asset);
  const source = state.doc.toString();
  const tree = ensureSyntaxTree(state, source.length, 100) ?? commonmarkLanguage.parser.parse(source);
  const before = shape(tree, source);
  const { main } = state.selection;
  const caret = main.empty && main.head === slot.pos;
  let block: SyntaxNode | null = tree.resolveInner(slot.pos, -1);
  while (block?.parent?.parent) block = block.parent;
  const point = standing(state, slot.pos, tree);
  const places: [number, boolean][] = [[point, false], [point, true]];
  // Last resorts, for example behind an unclosed fence: below or above the whole block.
  if (block?.parent) places.push([block.to, false], [block.from, false]);
  places.push([source.length, false], [0, false]);
  const title = titleEnd(tree);
  for (const [at, tight] of places) {
    if (at < title) continue;
    const line = state.doc.lineAt(at);
    const above = source.slice(line.from, at).trim() !== '';
    const rest = source.slice(at, line.to).trim() !== '';
    const upper = line.number > 1 && state.doc.line(line.number - 1).text.trim() !== '';
    const lower = line.number < state.doc.lines && state.doc.line(line.number + 1).text.trim() !== '';
    const lead = above ? (tight ? '\n' : '\n\n') : upper && !tight ? '\n' : '';
    const follows = caret && at === slot.pos;
    const tail = rest ? (tight ? '\n' : '\n\n') : tight ? '' : follows ? '\n\n' : lower ? '\n' : '';
    const from = at + lead.length, to = from + text.length;
    const insert = lead + text + tail + (follows && !rest && !tight && lower ? '\n' : '');
    const after = source.slice(0, at) + insert + source.slice(at);
    const next = commonmarkLanguage.parser.parse(after);
    const image = next.resolveInner(from + 1, 1);
    const node = image.name === 'Image' ? image : image.parent;
    if (node?.name !== 'Image' || node.from !== from || node.to !== to || shape(next, after, { from, to }) !== before) continue;
    return {
      from, to,
      spec: {
        changes: { from: at, insert },
        ...(follows && { selection: EditorSelection.cursor(to + tail.length) }),
        effects: landSlot.of({ id, at, skip: to + tail.length - at, ahead: slots.slice(0, turn).map((other) => other.id) }),
        // The author may be stepping through undone work. A picture that arrives then must not
        // clear what redo still holds, so it stays out of history.
        annotations: redoDepth(state) ? Transaction.addToHistory.of(false) : ownStep,
        userEvent: 'input.image',
      },
    };
  }
  return null;
}
