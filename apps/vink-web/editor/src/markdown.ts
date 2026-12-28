import { isolateHistory } from '@codemirror/commands';
import { decodeHTMLStrict } from 'entities';
import { commonmarkLanguage } from '@codemirror/lang-markdown';
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { EditorSelection, EditorState, Facet, Range } from '@codemirror/state';
import { Decoration, DecorationSet, EditorView, ViewPlugin, ViewUpdate, type WidgetType } from '@codemirror/view';
import type { SyntaxNode, Tree } from '@lezer/common';

export interface OutlineItem {
  level: number;
  title: string;
  from: number;
  isTitle: boolean;
  root: boolean;
  to: number;
  words: number;
}

export interface OutlineSnapshot {
  status: 'ready' | 'partial';
  generation: number;
  items: OutlineItem[];
  title: string;
  activeFrom: number | null;
  words: number;
  lineLevel: number;
  titlePosition: boolean;
  safe: boolean;
}

const HEADING_RE = /^(?:ATX|Setext)Heading([1-6])$/;
const SKIP_IN_HEADING = new Set([
  'HeaderMark',
  'EmphasisMark',
  'LinkMark',
  'URL',
  'CodeMark',
  'LinkTitle',
  'HTMLTag',
  'QuoteMark',
  'ListMark',
]);

function decodeHtmlEntity(raw: string): string {
  if (!raw.startsWith('&') || !raw.endsWith(';')) return raw;
  const inner = raw.slice(1, -1);
  if (inner.startsWith('#x') || inner.startsWith('#X')) {
    const code = Number.parseInt(inner.slice(2), 16);
    if (Number.isNaN(code) || code <= 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
      return '\uFFFD';
    }
    return String.fromCodePoint(code);
  }
  if (inner.startsWith('#')) {
    const code = Number.parseInt(inner.slice(1), 10);
    if (Number.isNaN(code) || code <= 0 || code > 0x10ffff || (code >= 0xd800 && code <= 0xdfff)) {
      return '\uFFFD';
    }
    return String.fromCodePoint(code);
  }
  return decodeHTMLStrict(raw);
}

function headingLevel(name: string): number {
  const match = HEADING_RE.exec(name);
  return match ? Number(match[1]) : 0;
}

function selectionTouches(state: EditorState, from: number, to: number): boolean {
  return state.selection.ranges.some((range) => range.from <= to && range.to >= from);
}

function flattenHeadingText(doc: EditorState['doc'], node: SyntaxNode): string {
  const walk = (current: SyntaxNode): string => {
    if (current.name === 'Autolink') return doc.sliceString(current.from + 1, current.to - 1);
    if (current.name === 'InlineCode') {
      const marks = current.getChildren('CodeMark');
      if (marks.length === 2) {
        const code = doc.sliceString(marks[0].to, marks[1].from).replace(/\n/g, ' ');
        return code.startsWith(' ') && code.endsWith(' ') && /[^ ]/.test(code)
          ? code.slice(1, -1) : code;
      }
    }
    let end = current.to;
    if (current.name === 'Link' || current.name === 'Image') {
      // For an inline destination, only the label contributes to the heading. Lezer leaves
      // whitespace around the URL and optional link title in gaps between its syntax nodes.
      const marks = current.getChildren('LinkMark');
      if (marks.length === 4) end = marks[1].from;
    } else if (current.name.startsWith('SetextHeading')) {
      // The underline line can include a block quote marker outside the heading's children.
      const underline = current.getChild('HeaderMark');
      if (underline) end = doc.lineAt(underline.from).from - 1;
    }
    let pos = current.from;
    let out = '';
    for (let child = current.firstChild; child && child.from < end; child = child.nextSibling) {
      out += doc.sliceString(pos, child.from);
      if (child.name === 'Escape') {
        out += doc.sliceString(child.from + 1, child.to);
      } else if (child.name === 'Entity') {
        out += decodeHtmlEntity(doc.sliceString(child.from, child.to));
      } else if (child.name === 'HardBreak') {
        out += '\n';
      } else if (!SKIP_IN_HEADING.has(child.name)) {
        out += walk(child);
      }
      pos = child.to;
    }
    out += doc.sliceString(pos, end);
    return out;
  };
  return walk(node)
    .replace(/[ \t]*(?:\r\n|\r|\n)[ \t]*/g, ' ')
    .replace(/\t/g, ' ')
    .trim();
}

export function extractOutline(
  state: EditorState,
  generation: number,
  budgetMs = 20,
): OutlineSnapshot {
  const fullTree = ensureSyntaxTree(state, state.doc.length, budgetMs);
  return outlineFromTree(state, fullTree ?? syntaxTree(state), generation, fullTree ? 'ready' : 'partial');
}

export function outlineFromTree(
  state: EditorState,
  tree: Tree,
  generation: number,
  status: OutlineSnapshot['status'],
): OutlineSnapshot {
  const items: OutlineItem[] = [];
  let title = '';
  let words = 0;
  let previous = 0;
  let safe = status === 'ready';
  const branches: OutlineItem[] = [];
  function count(to: number) {
    const block = state.doc.sliceString(previous, to);
    const n = block.match(/\S+/gu)?.length ?? 0;
    words += n;
    for (const chapter of branches) chapter.words += n;
  }
  tree.iterate({
    enter(ref) {
      if (ref.name === 'FencedCode' && ref.node.getChildren('CodeMark').length < 2) safe = false;
      const level = headingLevel(ref.name);
      if (!level) return;
      const node = ref.node;
      const root = !!node.parent?.type.isTop;
      const label = flattenHeadingText(state.doc, node);
      const isTitle = root && level === 1 && ref.from === tree.topNode.firstChild?.from && !!label;
      if (isTitle) title = label.normalize('NFC');
      const item = { level, title: label, from: ref.from, to: ref.to, root, isTitle, words: 0 };
      count(state.doc.lineAt(ref.from).from);
      previous = ref.to;
      if (root) {
        while (branches.length && branches[branches.length - 1].level >= level) branches.pop();
        branches.push(item);
      }
      items.push(item);
      return false;
    },
  });
  count(state.doc.length);
  return {status, generation, items, title, words, safe, ...outlineSelection(state, items, tree)};
}

// A caret in a paragraph under H2 still has paragraph style. Do not infer style from activeFrom.
export function outlineSelection(state: EditorState, items: OutlineItem[], tree = syntaxTree(state)) {
  const {from, to, head} = state.selection.main;
  const {doc} = state;
  const first = doc.lineAt(from);
  const last = doc.lineAt(Math.max(from, to - 1));
  const block = tree.topNode.firstChild;
  const titlePosition = !block || (first.from <= block.from && !/List|Blockquote|Code|HTML/.test(block.name));
  let lineLevel = -1;
  let index = 0;
  for (let n = first.number; n <= last.number; ++n) {
    const line = doc.line(n);
    if (!line.text.trim() && from !== to) continue;
    while (index < items.length && items[index].to < line.from) index++;
    const heading = items[index];
    const level = heading && heading.from <= line.to ? heading.level : 0;
    if (lineLevel !== -1 && lineLevel !== level) { lineLevel = 7; break; }
    lineLevel = level;
  }
  return {lineLevel: Math.max(lineLevel, 0), titlePosition, activeFrom: activeHeadingFrom(items, head)};
}

export function activeHeadingFrom(items: OutlineItem[], head: number): number | null {
  let active: number | null = null;
  for (const item of items) {
    if (item.from <= head) {
      active = item.from;
    } else {
      break;
    }
  }
  return active;
}

/** Extracts the first H1 title projection from raw Markdown source using CommonMark 0.31.2 core. */
export function extractFirstH1(source: string): string {
  const tree = commonmarkLanguage.parser.parse(source);
  const state = EditorState.create({ doc: source });
  let found = '';
  let done = false;
  tree.iterate({
    enter(nodeRef) {
      if (done) return false;
      if (headingLevel(nodeRef.name) === 1) {
        found = flattenHeadingText(state.doc, nodeRef.node).normalize('NFC');
        done = true;
        return false;
      }
      return undefined;
    },
  });
  return found;
}

// Compact editors keep heading source literal while sharing CommonMark inline decoration.
export const compactMarkdown = Facet.define<boolean, boolean>({ combine: values => values.includes(true) });

/** Draws an image reference this surface can show. `null` leaves the source as written. */
export const drawImage = Facet.define<
  (state: EditorState, node: SyntaxNode) => WidgetType | null,
  ((state: EditorState, node: SyntaxNode) => WidgetType | null) | undefined
>({ combine: (values) => values[0] });

/** The words of an image description, without Markdown escapes. */
export const imageAlt = (state: EditorState, node: SyntaxNode) => flattenHeadingText(state.doc, node);

const markerDeco = Decoration.mark({ class: 'cm-markdown-marker' });
// Measure the actual ATX prefix, including optional whitespace. Each tab occupies
// one cell in this decoration only. The source and selection offsets are unchanged.
function headingMarker(columns: number) {
  return Decoration.mark({
    class: 'cm-markdown-marker cm-heading-marker',
    attributes: { style: `--vk-heading-prefix: ${columns}ch` },
  });
}
const hideDeco = Decoration.replace({});
const boldDeco = Decoration.mark({ class: 'cm-writing-bold' });
const italicDeco = Decoration.mark({ class: 'cm-writing-italic' });
const codeDeco = Decoration.mark({ class: 'cm-writing-code' });
const linkDeco = Decoration.mark({ class: 'cm-writing-link' });

function buildLivePreviewDecorations(view: EditorView): DecorationSet {
  const decorations: Range<Decoration>[] = [];
  const { state } = view;
  const doc = state.doc;
  const compact = state.facet(compactMarkdown);
  const tree = syntaxTree(state);
  const decoratedHeadingLines = new Set<number>();
  const visitedNodes = new Set<string>();

  const pushRange = (deco: Decoration, from: number, to: number) => {
    if (from < to) {
      decorations.push(deco.range(from, to));
    }
  };

  // ViewPlugin replacements are inline. Keep line breaks in a multi-line link and hide
  // only the portions of its syntax that intersect the viewport, one line at a time.
  const hideLinkSyntax = (from: number, to: number) => {
    if (to <= doc.lineAt(from).to) {
      pushRange(hideDeco, from, to);
      return;
    }
    for (const visible of view.visibleRanges) {
      const start = Math.max(from, visible.from);
      const end = Math.min(to, visible.to);
      for (let pos = start; pos < end;) {
        const line = doc.lineAt(pos);
        pushRange(hideDeco, pos, Math.min(end, line.to));
        pos = line.to + 1;
      }
    }
  };

  const pushLine = (cls: string, lineFrom: number) => {
    if (!decoratedHeadingLines.has(lineFrom)) {
      decoratedHeadingLines.add(lineFrom);
      decorations.push(Decoration.line({ class: cls }).range(lineFrom));
    }
  };

  for (const range of view.visibleRanges) {
    tree.iterate({
      from: range.from,
      to: range.to,
      enter(nodeRef) {
        const name = nodeRef.name;
        const key = `${name}:${nodeRef.from}:${nodeRef.to}`;
        if (visitedNodes.has(key)) return undefined;
        visitedNodes.add(key);
        const level = compact ? 0 : headingLevel(name);
        if (level) {
          const isAtx = name.startsWith('ATX');
          const marks = nodeRef.node.getChildren('HeaderMark');
          if (isAtx) {
            const line = doc.lineAt(nodeRef.from);
            pushLine(`cm-writing-h${level}`, line.from);
            const active = view.hasFocus && selectionTouches(state, line.from, line.to);
            const openingMark = marks[0];
            const hasContent =
              openingMark !== undefined &&
              doc
                .sliceString(openingMark.to, marks.length > 1 ? marks[1].from : line.to)
                .trim().length > 0;
            for (let idx = 0; idx < marks.length; idx++) {
              const mark = marks[idx];
              const markLine = doc.lineAt(mark.from);
              if (idx === 0) {
                const afterSpaces =
                  doc.sliceString(mark.to, markLine.to).match(/^[ \t]+/)?.[0].length ?? 0;
                const start = mark.from;
                if (active || !hasContent) {
                  pushRange(headingMarker(mark.to - mark.from + afterSpaces), mark.from, mark.to + afterSpaces);
                } else {
                  pushRange(hideDeco, start, mark.to + afterSpaces);
                }
              } else {
                const beforeSpaces =
                  doc.sliceString(markLine.from, mark.from).match(/[ \t]+$/)?.[0].length ?? 0;
                if (active) {
                  pushRange(markerDeco, mark.from, mark.to);
                } else {
                  pushRange(hideDeco, mark.from - beforeSpaces, mark.to);
                }
              }
            }
          } else {
            const underlineFrom = marks[0]?.from ?? nodeRef.to;
            const startLineNum = doc.lineAt(nodeRef.from).number;
            const lastTextLineNum = Math.max(
              startLineNum,
              doc.lineAt(Math.max(nodeRef.from, underlineFrom - 1)).number,
            );
            for (let ln = startLineNum; ln <= lastTextLineNum; ln++) {
              const line = doc.line(ln);
              pushLine(`cm-writing-h${level}`, line.from);
            }
            for (const mark of marks) {
              pushRange(markerDeco, mark.from, mark.to);
            }
          }
          return undefined;
        }

        if (name === 'StrongEmphasis' || name === 'Emphasis') {
          const active = selectionTouches(state, nodeRef.from, nodeRef.to);
          const marks = nodeRef.node.getChildren('EmphasisMark');
          const styleDeco = name === 'Emphasis' ? italicDeco : boldDeco;
          if (marks.length === 2) {
            if (active) {
              pushRange(markerDeco, marks[0].from, marks[0].to);
              pushRange(styleDeco, marks[0].to, marks[1].from);
              pushRange(markerDeco, marks[1].from, marks[1].to);
            } else {
              pushRange(hideDeco, marks[0].from, marks[0].to);
              pushRange(styleDeco, marks[0].to, marks[1].from);
              pushRange(hideDeco, marks[1].from, marks[1].to);
            }
          }
          return undefined;
        }

        if (name === 'InlineCode') {
          const active = selectionTouches(state, nodeRef.from, nodeRef.to);
          const marks = nodeRef.node.getChildren('CodeMark');
          if (marks.length === 2) {
            if (active) {
              pushRange(markerDeco, marks[0].from, marks[0].to);
              pushRange(codeDeco, marks[0].to, marks[1].from);
              pushRange(markerDeco, marks[1].from, marks[1].to);
            } else {
              pushRange(hideDeco, marks[0].from, marks[0].to);
              pushRange(codeDeco, marks[0].to, marks[1].from);
              pushRange(hideDeco, marks[1].from, marks[1].to);
            }
          }
          return undefined;
        }

        if (name === 'Link') {
          const active = selectionTouches(state, nodeRef.from, nodeRef.to);
          const marks = nodeRef.node.getChildren('LinkMark');
          if (marks.length >= 4) {
            if (active) {
              for (const mark of marks) {
                pushRange(markerDeco, mark.from, mark.to);
              }
              pushRange(linkDeco, marks[0].to, marks[1].from);
            } else {
              hideLinkSyntax(nodeRef.from, marks[0].to);
              pushRange(linkDeco, marks[0].to, marks[1].from);
              hideLinkSyntax(marks[1].from, nodeRef.to);
            }
          }
          return undefined;
        }

        if (name === 'Image') {
          const { from, to } = nodeRef;
          // Moving the caret into the reference opens its source, as for every other mark.
          const entered = state.selection.ranges.some((range) =>
            range.from < to && range.to > from && (range.from > from || range.to < to));
          const widget = entered || to > doc.lineAt(from).to ? null : state.facet(drawImage)?.(state, nodeRef.node);
          if (!widget) return undefined;
          decorations.push(Decoration.replace({ widget }).range(from, to));
          return false;
        }

        if (name === 'QuoteMark') {
          const line = doc.lineAt(nodeRef.from);
          if (!decoratedHeadingLines.has(line.from)) {
            decorations.push(Decoration.line({ class: 'cm-writing-quote' }).range(line.from));
          }
          const active = selectionTouches(state, line.from, line.to);
          const trailingSpace = doc.sliceString(nodeRef.to, nodeRef.to + 1) === ' ' ? 1 : 0;
          if (active) {
            pushRange(markerDeco, nodeRef.from, nodeRef.to);
          } else {
            pushRange(hideDeco, nodeRef.from, nodeRef.to + trailingSpace);
          }
          return undefined;
        }

        if (name === 'CodeMark' || name === 'ListMark') {
          pushRange(markerDeco, nodeRef.from, nodeRef.to);
          return undefined;
        }

        return undefined;
      },
    });
  }

  return Decoration.set(decorations, true);
}

export const livePreviewPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = buildLivePreviewDecorations(view);
    }

    update(update: ViewUpdate) {
      if (update.view.composing || update.view.compositionStarted) {
        this.decorations = this.decorations.map(update.changes);
        return;
      }
      if (
        update.docChanged ||
        update.selectionSet ||
        update.focusChanged ||
        update.viewportChanged ||
        update.geometryChanged ||
        syntaxTree(update.startState) !== syntaxTree(update.state)
      ) {
        this.decorations = buildLivePreviewDecorations(update.view);
      }
    }
  },
  {
    decorations: (value) => value.decorations,
  },
);

export const markdownExtension = [commonmarkLanguage, livePreviewPlugin];

export function applyHeading(view: EditorView, level: number): boolean {
  if (view.composing || view.compositionStarted || view.state.readOnly) {
    return false;
  }
  const {state} = view;
  const {from, to} = state.selection.main;
  const {doc} = state;
  const tree = ensureSyntaxTree(state, doc.length, 80);
  if (!tree || !Number.isInteger(level) || level < 0 || level > 6) return false;
  const prefix = level ? '#'.repeat(level) + ' ' : '';
  const changes = [];
  let start = doc.lineAt(from).number;
  let end = doc.lineAt(Math.max(from, to - 1)).number;
  const underlines = new Set<number>();
  // Setext is one block, even with the caret on the underline.
  for (let node = tree.topNode.firstChild; node; node = node.nextSibling) {
    if (node.from > doc.line(end).to) break;
    if (node.to < doc.line(start).from) continue;
    if (node.name.startsWith('SetextHeading')) {
      start = Math.min(start, doc.lineAt(node.from).number);
      const underline = doc.lineAt(node.to).number;
      underlines.add(underline);
      end = Math.max(end, underline);
    } else if (node.name !== 'Paragraph' && !headingLevel(node.name)) return false;
  }
  for (let n = start; n <= end; ++n) {
    const line = doc.line(n);
    if (underlines.has(n)) {
      changes.push({from: line.from - 1, to: line.to, insert: ''});
      continue;
    }
    if (from !== to && !line.text.trim()) continue;
    const existing = line.text.match(/^ {0,3}#{1,6}(?:[ \t]+|$)/)?.[0] ?? '';
    if (existing !== prefix) changes.push({from: line.from, to: line.from + existing.length, insert: prefix});
    if (!level && existing) {
      const closing = line.text.slice(existing.length).match(/(?:^|[ \t]+)#+[ \t]*$/)?.[0];
      if (closing) changes.push({from: line.to - closing.length, to: line.to, insert: ''});
    }
  }
  if (changes.length) {
    const set = state.changes(changes);
    view.dispatch({changes: set, selection: state.selection.map(set, 1),
      annotations: isolateHistory.of('full'), userEvent: 'input.format'});
  }
  view.focus();
  return true;
}

export function applyInlineFormat(view: EditorView, kind: 'bold' | 'italic' | 'link'): boolean {
  if (view.composing || view.compositionStarted || view.state.readOnly) return false;
  const { anchor, head } = view.state.selection.main;
  const edit = kind === 'link'
    ? formatEdit(view.state.doc.toString(), anchor, head, kind)
    : documentEmphasisEdit(view.state, kind);
  if (!edit) return false;
  view.dispatch({changes: {from: edit.from, to: edit.to, insert: edit.insert},
    selection: EditorSelection.single(edit.anchor, edit.head), userEvent: 'input.format', scrollIntoView: true});
  view.focus();
  return true;
}

export const FORMAT_BOLD = 1;
export const FORMAT_ITALIC = 2;
export const FORMAT_HEADING = 4;
export const FORMAT_LINK = 8;

/** Active inline/block formatting bits at the current document selection. */
export function documentFormatState(state: EditorState): number {
  return inspectSelection(state, syntaxTree(state)).bits;
}

interface Span { from: number; to: number }
interface StyledLine extends Span { start: number; end: number; bit: number }

const protectedNodes = new Set(['FencedCode', 'CodeBlock', 'InlineCode', 'URL', 'LinkTitle', 'LinkLabel', 'HTMLBlock', 'HTMLTag', 'HorizontalRule']);
const prefixMarks = new Set(['ListMark', 'QuoteMark', 'HeaderMark']);

/** The pressed buttons and the edit command use the same CommonMark boundaries.
 * For ranges, ignore indentation, structural prefixes and blank lines on both paths. */
function inspectSelection(state: EditorState, tree: Tree) {
  const {from, to, empty} = state.selection.main;
  const prefixes = new Map<number, number>(), suffixes = new Map<number, number>();
  const runs = new Map<number, StyledLine>();
  let active = 0, protectedText = false;
  tree.iterate({from, to, enter(node) {
    const {name} = node;
    if (name === 'StrongEmphasis' || name === 'Emphasis') {
      const marks = node.node.getChildren('EmphasisMark');
      if (marks.length !== 2) return;
      const bit = name === 'StrongEmphasis' ? FORMAT_BOLD : FORMAT_ITALIC;
      const start = marks[0].to, end = marks[1].from;
      if (from >= start && to <= end) active |= bit;
      if (!empty) {
        const run = {from: node.from, to: node.to, start, end, bit};
        runs.set(node.from, run);
        runs.set(start, run);
      }
    } else if (headingLevel(name)) {
      active |= FORMAT_HEADING;
    } else if (name === 'Link' || name === 'Image') {
      if (name === 'Link') active |= FORMAT_LINK;
      // A new []() has no URL node yet. Protect the insertion point left by Mod-k.
      if (empty) {
        const marks = node.node.getChildren('LinkMark');
        if (marks.length === 4 && from >= marks[2].to && from <= marks[3].from) protectedText = true;
      }
    } else if (protectedNodes.has(name) && (
      (from < node.to && to > node.from) ||
      // Lezer excludes the URL delimiters and the newline after indented code.
      // At either boundary an insertion would still change the destination or code.
      (empty && (name === 'URL' || name === 'CodeBlock') && node.from <= from && from <= node.to)
    )) {
      protectedText = true;
    } else if (!empty && prefixMarks.has(name)) {
      const number = state.doc.lineAt(node.from).number;
      if (name === 'HeaderMark' && node.from !== node.node.parent?.from) {
        suffixes.set(number, node.from);
      } else {
        prefixes.set(number, node.to);
      }
    }
  }});

  const spans: Span[] = [];
  let common = FORMAT_BOLD | FORMAT_ITALIC;
  if (!empty) {
    const last = state.doc.lineAt(to - 1).number;
    for (let n = state.doc.lineAt(from).number; n <= last; n++) {
      const line = state.doc.line(n);
      const start = Math.max(from, prefixes.get(n) ?? line.from);
      const text = state.sliceDoc(start, Math.min(to, suffixes.get(n) ?? line.to));
      const core = text.trim();
      if (!core) continue;
      const left = start + text.indexOf(core), right = left + core.length;
      spans.push({from: left, to: right});
      const run = runs.get(left);
      common &= run && (run.to === right || run.end === right) ? run.bit : 0;
    }
  }
  return {bits: spans.length ? active | common : active, active, spans, runs, protectedText};
}

/** Formats that cover the whole selection, or the caret's current inline content.
 * CommonMark syntax keeps escaped markers and code literals from appearing active. */
export function commentFormatState(doc: string, anchor: number, head: number): number {
  const from = Math.min(anchor, head), to = Math.max(anchor, head);
  let bits = 0;
  commonmarkLanguage.parser.parse(doc).iterate({enter(node) {
    const bit = node.name === 'StrongEmphasis' ? 1 : node.name === 'Emphasis' ? 2 : 0;
    if (!bit) return;
    const marks = node.node.getChildren('EmphasisMark');
    if (marks.length >= 2 && from >= marks[0].to && to <= marks[marks.length - 1].from) bits |= bit;
  }});
  return bits;
}

/** One Markdown command, expressed as a single replacement and resulting UTF-16 selection. */
export type CommentFormat = 'bold' | 'italic' | 'link' | 'quote' | 'list';
export interface FormatEdit { from: number; to: number; insert: string; anchor: number; head: number }

type Emphasis = 'bold' | 'italic';
const vietnameseWords = typeof Intl.Segmenter === 'function'
  ? new Intl.Segmenter('vi', { granularity: 'word' }) : undefined;

/** Only a caret strictly inside a word expands. A caret after a word starts new formatting. */
function wordUnderCaret(state: EditorState, pos: number) {
  const line = state.doc.lineAt(pos);
  const part = vietnameseWords?.segment(line.text).containing(pos - line.from);
  if (!part?.isWordLike) return vietnameseWords ? null : state.wordAt(pos);
  const from = line.from + part.index;
  return { from, to: from + part.segment.length };
}

function documentEmphasisEdit(state: EditorState, kind: Emphasis): FormatEdit | null {
  const {anchor, head, empty} = state.selection.main;
  const doc = state.doc.toString();
  const tree = ensureSyntaxTree(state, doc.length, 20) ?? commonmarkLanguage.parser.parse(doc);
  const bit = kind === 'bold' ? FORMAT_BOLD : FORMAT_ITALIC;
  const {active, spans, runs, protectedText} = inspectSelection(state, tree);
  if (protectedText) return null;
  if (empty) {
    const word = !(active & bit) && wordUnderCaret(state, head);
    if (word && word.from < head && head < word.to) {
      const edit = toggleEmphasis(doc, word.from, word.to, kind, tree);
      if (!edit) return null;
      const caret = edit.anchor + head - word.from;
      return {...edit, anchor: caret, head: caret};
    }
    return toggleEmphasis(doc, anchor, head, kind, tree);
  }

  if (!spans.length) return null;
  const from = spans[0].from, to = spans[spans.length - 1].to;
  if (spans.length === 1 || (active & bit)) {
    return toggleEmphasis(doc, anchor > head ? to : from, anchor > head ? from : to, kind, tree);
  }
  const lines = spans.map(({from, to}) => {
    const run = runs.get(from);
    return run?.bit === bit && (run.to === to || run.end === to) ? run : {from, to, start: from, end: to, bit: 0};
  });
  return multilineEmphasis(doc, lines, kind, anchor > head);
}

/** Inspect the candidate tree once, even for Select All. Never splice a delimiter
 * across a paragraph, list item or blank line. */
function multilineEmphasis(doc: string, lines: StyledLine[], kind: Emphasis, backwards: boolean): FormatEdit | null {
  const name = kind === 'bold' ? 'StrongEmphasis' : 'Emphasis';
  const mark = kind === 'bold' ? '**' : '*';
  const remove = lines.every(line => line.start > line.from);
  const from = lines[0].from, to = lines[lines.length - 1].to;
  const expected = new Map<number, number>();
  let pos = from, insert = '';
  for (const line of lines) {
    insert += doc.slice(pos, line.from);
    const content = doc.slice(line.start, line.end);
    if (remove) {
      insert += content;
    } else {
      insert += line.start === line.from ? mark : doc.slice(line.from, line.start);
      expected.set(from + insert.length, from + insert.length + content.length);
      insert += content + (line.end === line.to ? mark : doc.slice(line.end, line.to));
    }
    pos = line.to;
  }
  if (!remove) {
    const candidate = commonmarkLanguage.parser.parse(doc.slice(0, from) + insert + doc.slice(to));
    candidate.iterate({from, to: from + insert.length, enter(node) {
      if (node.name !== name) return;
      const marks = node.node.getChildren('EmphasisMark');
      if (marks.length === 2 && expected.get(marks[0].to) === marks[1].from) expected.delete(marks[0].to);
    }});
    if (expected.size) return null;
  }
  const end = from + insert.length;
  return {from, to, insert, anchor: backwards ? end : from, head: backwards ? from : end};
}

export function commentFormatEdit(doc: string, anchor: number, head: number, kind: CommentFormat): FormatEdit | null {
  if (kind !== 'bold' && kind !== 'italic') return formatEdit(doc, anchor, head, kind);
  return toggleEmphasis(doc, anchor, head, kind, commonmarkLanguage.parser.parse(doc));
}

/** Shared command for a caret or a single run. Reject ambiguous partial crossings. */
function toggleEmphasis(doc: string, anchor: number, head: number, kind: Emphasis, tree: Tree): FormatEdit | null {
  const from = Math.min(anchor, head), to = Math.max(anchor, head), reversed = anchor > head;
  const bit = kind === 'bold' ? FORMAT_BOLD : FORMAT_ITALIC, name = kind === 'bold' ? 'StrongEmphasis' : 'Emphasis';
  const runs: {from:number; to:number; openEnd:number; closeStart:number; open:string; close:string}[] = [];
  tree.iterate({from, to, enter(node) {
    if (node.name !== name) return;
    const marks = node.node.getChildren('EmphasisMark');
    if (marks.length < 2) return;
    const first = marks[0], last = marks[marks.length - 1];
    runs.push({from:node.from, to:node.to, openEnd:first.to, closeStart:last.from,
      open:doc.slice(first.from, first.to), close:doc.slice(last.from, last.to)});
  }});
  const orient = (start:number, end:number) => reversed ? {anchor:end, head:start} : {anchor:start, head:end};
  const inside = runs.filter(r => from >= r.openEnd && to <= r.closeStart)
    .sort((a,b) => (a.to-a.from) - (b.to-b.from))[0];
  const exact = runs.find(r => from === r.from && to === r.to);
  const run = inside ?? exact;
  if (run) {
    const content = doc.slice(run.openEnd, run.closeStart);
    if (from === to || run === exact || (from === run.openEnd && to === run.closeStart)) {
      const start = from === to ? from - run.open.length : run.from;
      const end = from === to ? start : start + content.length;
      const candidate = doc.slice(0,run.from) + content + doc.slice(run.to);
      if ((commentFormatState(candidate,start,end) & bit) !== 0) return null;
      return {from:run.from, to:run.to, insert:content, ...orient(start,end)};
    }
    // An entire nested emphasis can travel with the selection, preserving that style.
    let splitFrom = from, splitTo = to;
    tree.iterate({from, to, enter(node) {
      if (node.name !== 'Emphasis' && node.name !== 'StrongEmphasis') return;
      const marks = node.node.getChildren('EmphasisMark');
      if (marks.length >= 2 && node.from >= run.openEnd && node.to <= run.closeStart &&
          marks[0].to === from && marks[marks.length - 1].from === to) {
        splitFrom = node.from; splitTo = node.to;
      }
    }});
    const prefix = doc.slice(run.openEnd, splitFrom), selected = doc.slice(splitFrom,splitTo), suffix = doc.slice(splitTo,run.closeStart);
    // Refuse partial crossings through nested syntax instead of changing its meaning.
    if (['*', '_', '`', '\\', '[', ']', '<', '>', '\n'].some(char => prefix.includes(char) || suffix.includes(char))) return null;
    // CommonMark cannot enclose leading/trailing whitespace in emphasis delimiters.
    const decorate = (text:string) => {
      const core = text.trim(), offset = core ? text.indexOf(core) : text.length;
      return {core, offset, text: core ? text.slice(0,offset) + run.open + core + run.close + text.slice(offset+core.length) : text};
    };
    const left = decorate(prefix), right = decorate(suffix);
    const insert = left.text + selected + right.text, selectedStart = run.from + left.text.length;
    const start = selectedStart + from - splitFrom, end = selectedStart + to - splitFrom;
    const candidate = doc.slice(0,run.from) + insert + doc.slice(run.to);
    const leftStart = run.from + left.offset + run.open.length;
    const rightStart = selectedStart + selected.length + right.offset + run.open.length;
    if ((commentFormatState(candidate,start,end) & bit) !== 0 ||
        (left.core && (commentFormatState(candidate,leftStart,leftStart+left.core.length) & bit) === 0) ||
        (right.core && (commentFormatState(candidate,rightStart,rightStart+right.core.length) & bit) === 0)) return null;
    return {from:run.from, to:run.to, insert, ...orient(start,end)};
  }
  if (from === to) return formatEdit(doc,anchor,head,kind);
  const overlaps = runs.filter(r => r.from < to && r.to > from);
  if (overlaps.some(r => r.from < from || r.to > to)) return null;
  let selected = doc.slice(from,to);
  const removals = overlaps.flatMap(r => [[r.from-from,r.openEnd-from],[r.closeStart-from,r.to-from]])
    .sort((a,b) => b[0]-a[0]);
  for (const [a,b] of removals) selected = selected.slice(0,a) + selected.slice(b);
  const mark = kind === 'bold' ? '**' : '*', insert = mark + selected + mark;
  const start = from + mark.length, end = start + selected.length;
  const candidate = doc.slice(0,from) + insert + doc.slice(to);
  if ((commentFormatState(candidate,start,end) & bit) === 0) return null;
  return {from,to,insert,...orient(start,end)};
}

export function formatEdit(doc: string, anchor: number, head: number, kind: CommentFormat): FormatEdit {
  const from = Math.min(anchor, head), to = Math.max(anchor, head);
  const selected = doc.slice(from, to);
  if (kind === 'link') {
    const insert = `[${selected}]()`;
    const caret = selected.length ? from + insert.length - 1 : from + 1;
    return {from, to, insert, anchor: caret, head: caret};
  }
  if (kind === 'bold' || kind === 'italic') {
    const mark = kind === 'bold' ? '**' : '*';
    if (from !== to && doc.slice(from - mark.length, from) === mark && doc.slice(to, to + mark.length) === mark) {
      return {from: from - mark.length, to: to + mark.length, insert: selected,
        anchor: from - mark.length, head: to - mark.length};
    }
    return {from, to, insert: mark + selected + mark,
      anchor: from + mark.length, head: to + mark.length};
  }
  const first = from === 0 ? 0 : doc.lastIndexOf('\n', from - 1) + 1;
  const lastPos = to > from ? to - 1 : to;
  const endIndex = doc.indexOf('\n', lastPos);
  const end = endIndex < 0 ? doc.length : endIndex;
  const prefix = kind === 'quote' ? '> ' : '- ';
  const starts = [first];
  for (let i = first; i < end; i++) if (doc[i] === '\n') starts.push(i + 1);
  const map = (pos: number) => pos + starts.filter(start => start <= pos).length * prefix.length;
  return {from: first, to: end, insert: prefix + doc.slice(first, end).replace(/\n/g, '\n' + prefix),
    anchor: map(anchor), head: map(head)};
}
