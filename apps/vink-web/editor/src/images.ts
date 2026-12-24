// Pictures in the document surface (WR-08, #1219): paste, drop, the chosen files, and what the author
// sees until a picture is part of the text. The page owns the session, the uploads and the App calls.
// It hears `onImage`, asks for prepared bytes, reports progress and hands over the id.
//
// A reference is drawn from the picture this session holds, or from the list the App linked to the
// opened draft (#1220). Without `onImage` nothing is taken in and only the latter are drawn.

import { undo } from '@codemirror/commands';
import { syntaxTree } from '@codemirror/language';
import { EditorSelection, type EditorState, type Extension, type Transaction } from '@codemirror/state';
import { Decoration, EditorView, keymap, WidgetType, type Command } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { drawImage, imageAlt } from './markdown';
import { MAX_BYTES, type PrepareFailure } from './images/container';
import { createImagePreparer, type ImageJob } from './images/prepare';
import { addSlots, assetOf, dropSlots, escapeAlt, landing, ownStep, slotField, slotState, standing } from './images/slots';

/**
 * `start`: prepare and upload it. `stop`: it left the text, ignore every late answer. `replace`: the
 * author chose another file for the same place. `landed:<asset>`: its reference is now text.
 * `waiting`: the number is how many pictures are not text yet, not an id.
 */
export type ImageEvent = 'start' | 'stop' | 'retry' | 'replace' | 'waiting' | `landed:${string}`;

/** An image the App linked to the opened draft, at its private address. */
export interface StoredPicture { asset: string; url: string; width: number; height: number }

export type ImageState = PrepareFailure
  | 'preparing' | 'uploading' | 'needs_text' | 'needs_draft'
  | 'network' | 'busy' | 'quota' | 'session' | 'refused';

/** What the page may upload. `sha256` is the digest of exactly these bytes. */
export type PreparedImage =
  | { status: 'ready'; blob: Blob; mime: string; bytes: number; sha256: string }
  | { status: 'failed'; code: PrepareFailure }
  | { status: 'cancelled' };

const UNREADABLE = 'Không đọc được ảnh này. Hãy chọn ảnh khác.';
const UNPREPARED = 'Chưa chuẩn bị được ảnh này.';
/**
 * Gboard in Chrome on Android announces no composition here: it erases and rewrites the word it is in,
 * and forgets that word when the text changes under it. The next tone key then stays a plain letter.
 * So a picture waits for the end of the word, or for this long without a key.
 */
const WORD_PAUSE_MS = 2000;
/** Not the words of a failed upload: this picture is stored, and removing it would lose it. */
const UNSHOWN = 'Chưa xem được ảnh. Ảnh vẫn còn trong bản nháp.';
/** Named by its description, so the author knows which one even with no picture to look at. */
const unusableWords = (alt: string) => `Ảnh ${alt ? `“${alt}” ` : 'này '}không dùng được trong bài. Bỏ ảnh để lưu tiếp.`;
/**
 * Words beside a picture. `retry` offers another attempt, `other` another file when this one can
 * never pass, `calm` marks progress, `note` asks for text.
 */
const COPY: Record<ImageState, { text: string; retry?: true; other?: true; calm?: true; note?: true }> = {
  preparing: { text: 'Đang chuẩn bị ảnh…', calm: true },
  uploading: { text: 'Đang tải ảnh…', calm: true },
  needs_text: { text: 'Thêm tiêu đề hoặc vài chữ để lưu ảnh.', note: true },
  needs_draft: { text: 'Ảnh sẽ tải lên khi bản nháp được lưu.', calm: true },
  network: { text: 'Chưa tải được ảnh này.', retry: true },
  busy: { text: 'Máy chủ đang bận, chưa tải được ảnh này.', retry: true },
  quota: { text: 'Đã hết chỗ cho ảnh mới.', retry: true },
  session: { text: 'Hãy đăng nhập lại để tải ảnh.', retry: true },
  refused: { text: 'Không tải được ảnh vào bài này.' },
  unsupported_type: { text: 'Chỉ nhận ảnh JPEG, PNG hoặc WebP.', other: true },
  animated: { text: 'Chưa nhận ảnh động. Hãy chọn ảnh tĩnh.', other: true },
  corrupt: { text: UNREADABLE, other: true },
  codec_failed: { text: UNREADABLE, other: true },
  file_unreadable: { text: 'Không đọc được tệp. Hãy chọn lại ảnh.', other: true },
  file_too_large: { text: `Ảnh nặng quá ${MAX_BYTES / 1024 / 1024} MB.`, other: true },
  dimensions_too_large: { text: 'Ảnh vượt quá 8.192 pixel mỗi cạnh hoặc 25 triệu pixel.', other: true },
  output_too_large: { text: 'Ảnh vẫn quá nặng sau khi thu nhỏ. Hãy chọn ảnh khác.', other: true },
  out_of_memory: { text: UNPREPARED, retry: true },
  timed_out: { text: UNPREPARED, retry: true },
  worker_unavailable: { text: UNPREPARED, retry: true },
  unsupported_browser: { text: 'Trình duyệt này chưa chèn được ảnh.' },
};

interface Picture { url: string; width: number; height: number }

/** One inserted file, from the paste until the surface goes away. */
interface Job {
  id: number;
  file: Blob;
  /** Place in its own paste, for example 2 of 3. */
  turn: number;
  total: number;
  alt: string;
  card: Card;
  task?: ImageJob;
  prepared?: Promise<PreparedImage>;
  picture?: Picture;
  asset?: string;
}

function element<K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text = ''): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  el.className = className;
  el.textContent = text;
  return el;
}

function action(text: string, name: string, run: () => void): HTMLButtonElement {
  const button = element('button', '', text);
  button.type = 'button';
  if (name !== text) button.setAttribute('aria-label', name);
  button.onclick = run;
  return button;
}

/** The picture, its state and its actions. The same frame before and after it becomes text. */
class Card {
  readonly dom = element('div', 'vk-image-slot');
  private readonly row = element('div', 'vk-image-slot__row');
  private readonly words = element('span', 'vk-image-slot__state');
  private readonly describe: HTMLButtonElement;
  private field?: HTMLElement;
  private image?: HTMLImageElement;
  private alt = '';

  constructor(private readonly name: string, private readonly onAlt: (text: string) => void) {
    this.dom.contentEditable = 'false';
    this.dom.setAttribute('role', 'group');
    this.describe = action('', '', () => this.edit());
    this.dom.append(this.row);
    this.describeAs('');
  }

  get editing() { return this.field !== undefined; }

  /** Reading order stays: picture, state, actions. */
  show(text: string, actions: HTMLButtonElement[], tone: 'calm' | 'note' | 'problem' | 'done') {
    this.dom.dataset.tone = tone;
    if (this.words.textContent !== text) this.words.textContent = text;
    // Focus on a button that stays must survive a change of state.
    const held = this.row.contains(document.activeElement) ? document.activeElement as HTMLElement : undefined;
    this.row.replaceChildren(...(text ? [this.words] : []), ...actions, this.describe);
    if (held && document.activeElement !== held) {
      (held.isConnected ? held : actions[0] ?? this.describe).focus({ preventScroll: true });
    }
  }

  picture({ url, width, height }: Picture, failed?: () => void) {
    if (this.image) return;
    this.image = element('img', 'vk-image-slot__picture');
    this.image.width = width;
    this.image.height = height;
    this.image.alt = this.alt || 'Ảnh';
    if (failed) this.image.onerror = failed;
    this.image.src = url;
    this.image.draggable = false;
    this.dom.prepend(this.image);
    this.describeAs(this.alt);
  }

  /** Forgets the drawn picture, before another one or another attempt. */
  blank() {
    this.image?.remove();
    this.image = undefined;
  }

  describeAs(alt: string) {
    this.alt = alt;
    this.dom.setAttribute('aria-label', alt ? `${this.name}: ${alt}` : this.name);
    if (this.image) this.image.alt = alt || 'Ảnh';
    const text = alt ? 'Sửa mô tả ảnh' : 'Thêm mô tả ảnh';
    this.describe.textContent = text;
    this.describe.setAttribute('aria-label', this.name === 'Ảnh' ? text : `${text} ${this.name.slice(4)}`);
  }

  focusDescribe() { this.describe.focus({ preventScroll: true }); }

  private edit() {
    if (this.field) return;
    const label = element('label', 'vk-image-slot__alt', 'Mô tả ảnh');
    const input = element('input', '');
    input.value = this.alt;
    input.autocomplete = 'off';
    // The surface sits in the draft's save form. This field is not part of it.
    input.setAttribute('form', '');
    const close = (keep: boolean, focus: boolean) => {
      if (this.field !== label) return;
      this.field = undefined;
      label.remove();
      this.describe.hidden = false;
      if (focus) this.focusDescribe();
      const text = input.value.replace(/\s+/g, ' ').trim();
      if (keep && text !== this.alt) this.describeAs(text);
      this.onAlt(this.alt);
    };
    input.onkeydown = (event) => {
      if (event.isComposing || event.keyCode === 229 || (event.key !== 'Enter' && event.key !== 'Escape')) return;
      event.preventDefault();
      event.stopPropagation();
      close(event.key === 'Enter', true);
    };
    input.onblur = () => close(true, false);
    label.append(input);
    this.field = label;
    this.describe.hidden = true;
    this.row.after(label);
    input.focus({ preventScroll: true });
  }
}

class SlotWidget extends WidgetType {
  constructor(private readonly id: number, private readonly dom: () => HTMLElement) { super(); }
  eq(other: SlotWidget) { return other.id === this.id; }
  toDOM() { return this.dom(); }
  ignoreEvent() { return true; }
}

const cards = new WeakMap<HTMLElement, Card>();

/** A reference whose picture this session still holds. */
class PictureWidget extends WidgetType {
  constructor(private readonly asset: string, private readonly alt: string,
    private readonly build: (asset: string) => Card) { super(); }
  eq(other: PictureWidget) { return other.asset === this.asset && other.alt === this.alt; }
  toDOM() {
    const card = this.build(this.asset);
    card.describeAs(this.alt);
    cards.set(card.dom, card);
    return card.dom;
  }
  updateDOM(dom: HTMLElement) {
    if (dom.dataset.asset !== this.asset || dom.dataset.state === 'unusable') return false;
    cards.get(dom)?.describeAs(this.alt);
    return true;
  }
  ignoreEvent() { return true; }
}

/** A reference the App would not save: the card says so where it stands. */
class UnusableWidget extends WidgetType {
  constructor(private readonly asset: string, private readonly alt: string,
    private readonly build: (asset: string, alt: string) => Card) { super(); }
  eq(other: UnusableWidget) { return other.asset === this.asset && other.alt === this.alt; }
  toDOM() {
    const card = this.build(this.asset, this.alt);
    card.describeAs(this.alt);
    cards.set(card.dom, card);
    return card.dom;
  }
  ignoreEvent() { return true; }
}

/** Keys, not a paste and not a picture that enters or leaves. */
const byHand = (tr: Transaction) => tr.docChanged && (tr.isUserEvent('input') || tr.isUserEvent('delete')) &&
  !['input.paste', 'input.drop', 'input.image', 'delete.image'].some((event) => tr.isUserEvent(event));

const images = (files: Iterable<File>) => [...files].filter(({ type }) => type.startsWith('image/'));

/**
 * The pictures and the words of a paste, or `null` when it is a text paste.
 * Addresses in the HTML are never fetched.
 */
export function pasted(data: Pick<DataTransfer, 'files' | 'getData'>): { files: File[]; text: string } | null {
  const files = images(data.files);
  if (!files.length) return null;
  const text = data.getData('text/plain');
  const html = data.getData('text/html');
  // A file manager also offers the names or paths of the copied files.
  const names = [...data.files].map(({ name }) => name).filter(Boolean);
  const lines = text.split(/\r?\n/).filter((line) => line.trim());
  if (lines.every((line) => names.some((name) => line === name || /[\\/]/.test(line) && line.endsWith(name)))) {
    return { files, text: '' };
  }
  // Office apps add a picture of the copied words. Their HTML then names no picture.
  return html && !/<img[\s>]/i.test(html) ? null : { files, text };
}

export interface Images {
  extension: Extension;
  /** Opens the system's file dialog. The files go where the caret is now. */
  choose(): boolean;
  prepare(id: number): Promise<PreparedImage>;
  report(id: number, state: ImageState): void;
  land(id: number, asset: string): void;
  /** The App would not save these references. */
  refuse(assets: readonly string[]): void;
  /** Shows and focuses the first picture that needs the author. */
  reveal(): boolean;
  waiting(): boolean;
  dispose(): void;
}

export function documentImages(host: HTMLElement, current: () => EditorView,
  options: { onImage?: (id: number, event: ImageEvent) => void; stored?: readonly StoredPicture[] }): Images {
  const takes = Boolean(options.onImage);
  const onImage = options.onImage ?? (() => {});
  const preparer = createImagePreparer();
  const jobs = new Map<number, Job>();
  const pictures = new Map<string, Picture>();
  for (const { asset, ...picture } of options.stored ?? []) pictures.set(asset, picture);
  const unusable = new Set<string>();
  const unshown = new Set<string>();
  const announcer = element('div', 'vk-ui-visually-hidden');
  announcer.setAttribute('role', 'status');
  host.append(announcer);
  const paper = host.closest<HTMLElement>('.vk-editor-paper') ?? host;
  // Never shown: the page's own button opens it.
  const chooser = element('input', '');
  Object.assign(chooser, { type: 'file', accept: 'image/jpeg,image/png,image/webp', multiple: true, hidden: true });
  if (takes) host.append(chooser);
  let lastId = 0;
  let held: number | undefined;
  /** The waiting picture whose file the open dialog replaces. */
  let replacing: number | undefined;
  let opener: Element | null = null;
  let timer = 0;
  let anchored = false;
  let disposed = false;
  /** When a key last changed the word at the caret. Zero between words. */
  let typing = 0;

  const composing = (view: EditorView) => view.composing || view.compositionStarted;
  const slots = (state: EditorState) => state.field(slotField, false) ?? [];

  /** A picture that changes size above the caret must not push the line being written away. */
  const steady = (change: () => void) => {
    const view = current();
    const top = () => view.hasFocus ? view.coordsAtPos(view.state.selection.main.head)?.top : undefined;
    // Several changes of one frame share the place the author last saw.
    const before = anchored ? undefined : top();
    change();
    view.requestMeasure();
    if (before === undefined || before < 0 || before > window.innerHeight) return;
    anchored = true;
    requestAnimationFrame(() => {
      anchored = false;
      const after = disposed ? undefined : top();
      if (after === undefined || Math.abs(after - before) < 1) return;
      const scroller = paper.scrollHeight > paper.clientHeight && /auto|scroll/.test(getComputedStyle(paper).overflowY)
        ? paper : document.scrollingElement;
      if (scroller) scroller.scrollTop += after - before;
    });
  };

  const drop = (id: number) => {
    const view = current();
    const inside = jobs.get(id)?.card.dom.contains(document.activeElement);
    view.dispatch({ effects: dropSlots.of([id]), annotations: ownStep, userEvent: 'delete.image' });
    if (inside) view.focus();
  };

  const chooseOther = (id: number) => {
    replacing = id;
    opener = document.activeElement;
    chooser.multiple = false;
    chooser.click();
  };

  const show = (job: Job, state: ImageState) => {
    const { text, retry, other, calm, note } = COPY[state];
    const many = job.total > 1;
    const words = state === 'uploading' && many ? `Đang tải ảnh ${job.turn}/${job.total}…` : text;
    const which = many ? ` ${job.turn}` : '';
    const leave = calm ? 'Hủy' : 'Bỏ ảnh';
    // A screen reader hears a problem once, not at every repaint of the same one.
    const changed = job.card.dom.dataset.state !== state;
    job.card.dom.dataset.state = state;
    steady(() => job.card.show(words, [
      ...(retry ? [action('Thử lại', `Thử lại ảnh${which}`, () => onImage(job.id, 'retry'))] : []),
      ...(other ? [action('Chọn ảnh khác', `Chọn ảnh khác${which ? ` thay ảnh${which}` : ''}`, () => chooseOther(job.id))] : []),
      action(leave, calm ? `Hủy ảnh${which}` : `Bỏ ảnh${which}`, () => drop(job.id)),
    ], calm ? 'calm' : note ? 'note' : 'problem'));
    if (!calm && changed) announcer.textContent = many ? `Ảnh ${job.turn}: ${words}` : words;
  };

  /** How long the author's own word still keeps the text to itself. */
  const busy = (view: EditorView) => {
    // On Android the composition ends on an EditContext, whose events never reach the page's elements.
    if (composing(view)) return 200;
    return typing && view.hasFocus ? Math.max(0, typing + WORD_PAUSE_MS - performance.now()) : 0;
  };

  /** Writes every picture that has its id. An open composition, word or description finishes first. */
  const flush = () => {
    const view = current();
    if (disposed || view.state.readOnly || !slots(view.state).some(({ id }) => jobs.get(id)?.asset)) return;
    const wait = busy(view);
    if (wait) return flushSoon(wait);
    for (const { id } of slots(view.state)) {
      const job = jobs.get(id);
      if (!job?.asset || job.card.editing) continue;
      const landed = landing(view.state, id, job.asset, job.alt);
      if (!landed) continue;
      const focused = job.card.dom.contains(document.activeElement);
      onImage(id, `landed:${job.asset}`);
      steady(() => view.dispatch(landed.spec));
      if (focused) pictureCard(view, job.asset)?.focusDescribe();
    }
  };
  // The commit of a composition reaches the document shortly after `compositionend`.
  const flushSoon = (delay = 40) => {
    clearTimeout(timer);
    timer = window.setTimeout(flush, delay);
  };

  const pictureCard = (view: EditorView, asset: string) => {
    const dom = view.contentDOM.querySelector<HTMLElement>(`[data-asset="${asset}"]`);
    return dom ? cards.get(dom) : undefined;
  };

  const nodeOf = (view: EditorView, dom: HTMLElement): SyntaxNode | null => {
    const node = syntaxTree(view.state).resolveInner(view.posAtDOM(dom), 1);
    return node.name === 'Image' ? node : node.parent?.name === 'Image' ? node.parent : null;
  };

  const removeReference = (card: Card) => {
    const view = current(), node = nodeOf(view, card.dom);
    if (!node) return;
    view.dispatch({ changes: { from: node.from, to: node.to }, selection: EditorSelection.cursor(node.from),
      annotations: ownStep, userEvent: 'delete.image' });
    view.focus();
  };

  const buildPicture = (asset: string, refused = false): Card => {
    const card: Card = new Card('Ảnh', (alt) => {
      const view = current(), node = nodeOf(view, card.dom), marks = node?.getChildren('LinkMark');
      if (!node || !marks || marks.length < 2 || imageAlt(view.state, node) === alt) return;
      view.dispatch({ changes: { from: marks[0].to, to: marks[1].from, insert: escapeAlt(alt) },
        annotations: ownStep, userEvent: 'input.image' });
    });
    card.dom.dataset.asset = asset;
    const remove = () => action('Bỏ ảnh', 'Bỏ ảnh', () => removeReference(card));
    if (refused) return card;
    const picture = pictures.get(asset);
    const shown = () => {
      card.dom.dataset.state = 'stored';
      card.show('', [remove()], 'done');
    };
    // The frame and the description stay: only the bytes are missing.
    const failed = () => {
      card.dom.dataset.state = 'unshown';
      card.show(UNSHOWN, [action('Thử lại', 'Thử tải lại ảnh', () => {
        card.blank();
        shown();
        card.picture(picture!, failed);
        card.focusDescribe();
      }), remove()], 'problem');
      if (!unshown.has(asset)) announcer.textContent = UNSHOWN;
      unshown.add(asset);
    };
    shown();
    if (picture) card.picture(picture, failed);
    return card;
  };

  const buildUnusable = (asset: string, alt: string): Card => {
    const card = buildPicture(asset, true);
    card.dom.dataset.state = 'unusable';
    card.show(unusableWords(alt), [action('Bỏ ảnh', 'Bỏ ảnh', () => removeReference(card))], 'problem');
    return card;
  };

  // A 422 can also identify a malformed destination. Only a canonical asset can
  // ever resolve to bytes. A malformed target is useful solely for its error card.
  const reference = (state: EditorState, node: SyntaxNode) => {
    const asset = assetOf(state, node);
    if (asset || !unusable.size) return asset;
    const url = node.getChild('URL');
    const target = url && state.sliceDoc(url.from, url.to).replace(/^<|>$/g, '');
    return target && unusable.has(target) ? target : null;
  };

  const firstRefused = (state: EditorState) => {
    let pos: number | undefined;
    if (unusable.size) syntaxTree(state).iterate({ enter(node) {
      if (pos !== undefined) return false;
      if (node.name === 'Image' && unusable.has(reference(state, node.node) ?? '')) pos = node.from;
    } });
    return pos;
  };

  /** Whether the reference stands for one picture, so it is drawn and removed as one thing. */
  const drawn = (state: EditorState, node: SyntaxNode): boolean => {
    const asset = reference(state, node);
    return asset !== null && (pictures.has(asset) || unusable.has(asset));
  };

  const job = (id: number, file: Blob, turn: number, total: number): Job => {
    const made: Job = { id, file, turn, total, alt: '',
      card: new Card(total > 1 ? `Ảnh ${turn}` : 'Ảnh', (alt) => { made.alt = alt; flushSoon(); }) };
    made.card.dom.dataset.slot = String(id);
    return made;
  };

  /** Another file for the same place: the picture keeps its position and its turn. */
  const replace = (id: number, file: Blob) => {
    const old = jobs.get(id);
    if (!old || !slots(current().state).some((slot) => slot.id === id)) return;
    old.task?.release();
    old.file = file;
    old.task = old.prepared = old.picture = old.asset = undefined;
    old.card.blank();
    show(old, 'preparing');
    onImage(id, 'replace');
    old.card.dom.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
  };

  /** Puts files in the text at `at`, behind the words of the same paste. Never removes text. */
  const place = (files: File[], at: number, text?: string) => {
    const view = current(), { state } = view;
    const typed = text ? state.replaceSelection(state.toText(text)) : undefined;
    const base = typed ? state.update(typed).state : state;
    if (typed) at = base.selection.main.head;
    const pos = standing(base, at);
    const added = files.map((file, index) => {
      const id = ++lastId;
      jobs.set(id, job(id, file, index + 1, files.length));
      return { id, pos };
    });
    view.dispatch({
      ...typed,
      selection: EditorSelection.cursor(at),
      effects: [addSlots.of(added)],
      annotations: ownStep,
      userEvent: 'input.paste',
      scrollIntoView: true,
    });
  };

  const dropped = (event: DragEvent): boolean => {
    const view = current();
    const files = images(event.dataTransfer?.files ?? []);
    if (!files.length || view.state.readOnly) return false;
    event.preventDefault();
    place(files, view.posAtCoords({ x: event.clientX, y: event.clientY }, false));
    view.focus();
    return true;
  };
  // A file released beside the column would otherwise replace the page with the picture.
  const outside = (event: DragEvent) => {
    if (event.defaultPrevented || !event.dataTransfer?.types.includes('Files')) return;
    if (event.type === 'dragover') event.preventDefault();
    else dropped(event);
  };
  if (takes) {
    paper.addEventListener('dragover', outside);
    paper.addEventListener('drop', outside);
  }

  // The browser usually puts the focus back after the dialog. Someone who moved on keeps their place.
  const stayed = () => [document.body, opener].includes(document.activeElement);
  chooser.onclick = (event) => event.stopPropagation();
  chooser.oncancel = () => {
    held = replacing = undefined;
    if (stayed() && opener instanceof HTMLElement) opener.focus();
  };
  chooser.onchange = () => {
    // The author named these files, so one that is not a picture gets its answer in the text too.
    const view = current(), chosen = [...chooser.files ?? []], at = held ?? view.state.selection.main.to;
    const other = replacing;
    held = replacing = undefined;
    // The same file can be chosen again.
    chooser.value = '';
    chooser.multiple = true;
    if (!chosen.length || view.state.readOnly) return;
    if (other !== undefined) return replace(other, chosen[0]);
    place(chosen, at);
    if (stayed()) view.focus();
  };

  const removeBeside = (forward: boolean): Command => (view) => {
    const { state } = view, { main } = state.selection;
    if (!main.empty || state.readOnly || composing(view)) return false;
    const last = forward ? undefined : slots(state).filter(({ pos }) => pos === main.head).at(-1);
    if (last) {
      drop(last.id);
      return true;
    }
    const inner = syntaxTree(state).resolveInner(main.head, forward ? 1 : -1);
    const node = inner.name === 'Image' ? inner : inner.parent;
    if (node?.name !== 'Image' || (forward ? node.from : node.to) !== main.head || !drawn(state, node)) return false;
    view.dispatch({ changes: { from: node.from, to: node.to }, annotations: ownStep, userEvent: 'delete.image', scrollIntoView: true });
    return true;
  };

  const extension: Extension = [
    slotState,
    drawImage.of((state, node) => {
      const asset = reference(state, node);
      if (!asset) return null;
      if (unusable.has(asset)) return new UnusableWidget(asset, imageAlt(state, node), buildUnusable);
      return pictures.has(asset) ? new PictureWidget(asset, imageAlt(state, node), buildPicture) : null;
    }),
    EditorView.decorations.compute([slotField], (state) => Decoration.set(slots(state).map(({ id, pos }) =>
      Decoration.widget({ widget: new SlotWidget(id, () => jobs.get(id)!.card.dom), side: -1 }).range(pos)))),
    keymap.of([{ key: 'Backspace', run: removeBeside(false) }, { key: 'Delete', run: removeBeside(true) }]),
    EditorView.domEventHandlers({
      paste(event, view) {
        const found = takes && event.clipboardData && !view.state.readOnly ? pasted(event.clipboardData) : null;
        if (!found) return false;
        place(found.files, view.state.selection.main.to, found.text);
        return true;
      },
      drop: (event) => takes && dropped(event),
    }),
    EditorView.domEventObservers({ compositionend: () => flushSoon(), blur: () => flushSoon() }),
    EditorView.updateListener.of(({ view, state, startState, changes, transactions }) => {
      if (held !== undefined) held = changes.mapPos(held, -1);
      if (transactions.some(byHand)) {
        let last = '';
        changes.iterChanges((_from, _to, _at, _end, inserted) => { last = inserted.sliceString(inserted.length - 1); });
        // An erased letter is usually half of a rewritten one.
        typing = !last || /[\p{L}\p{M}\p{N}]/u.test(last) ? performance.now() : 0;
        flushSoon();
      }
      const before = slots(startState), after = slots(state);
      if (before !== after) {
        for (const { id } of after) {
          const job = jobs.get(id)!;
          if (before.some((slot) => slot.id === id)) continue;
          if (job.asset) flushSoon();
          else {
            show(job, 'preparing');
            onImage(id, 'start');
          }
        }
        for (const { id } of before) {
          const job = jobs.get(id)!;
          if (job.asset || after.some((slot) => slot.id === id)) continue;
          if (!job.prepared) job.task?.release();
          onImage(id, 'stop');
        }
        if (before.length !== after.length) onImage(after.length, 'waiting');
      }
      // Undoing a paste whose pictures are all text or gone changes nothing the author can see.
      const [tr] = transactions;
      if (transactions.length === 1 && tr.isUserEvent('undo') && !tr.docChanged && before === after &&
          tr.effects.some((effect) => effect.is(dropSlots))) undo(view);
    }),
  ];

  const prepared = async (job: Job): Promise<PreparedImage> => {
    const task = job.task = preparer.prepare(job.file);
    const outcome = await task.outcome;
    if (outcome.status !== 'ready') return outcome;
    if (!globalThis.crypto?.subtle) return { status: 'failed', code: 'unsupported_browser' };
    const { blob, mime, width, height } = outcome;
    const digest = new Uint8Array(await crypto.subtle.digest('SHA-256', await blob.arrayBuffer()));
    const url = task.previewUrl();
    if (url) {
      job.picture = { url, width, height };
      steady(() => job.card.picture({ url, width, height }));
    }
    return { status: 'ready', blob, mime, bytes: blob.size,
      sha256: Array.from(digest, (byte) => byte.toString(16).padStart(2, '0')).join('') };
  };

  return {
    extension,
    choose() {
      const { state } = current();
      if (!takes || state.readOnly) return false;
      held = state.selection.main.to;
      replacing = undefined;
      opener = document.activeElement;
      chooser.multiple = true;
      chooser.click();
      return true;
    },
    async prepare(id) {
      const job = jobs.get(id);
      if (!job || disposed) return { status: 'cancelled' };
      // The same bytes for every attempt: the App binds an upload command to one digest.
      const work = job.prepared ??= prepared(job);
      const outcome = await work;
      if (outcome.status !== 'ready' && job.prepared === work) job.prepared = undefined;
      return outcome;
    },
    report(id, state) {
      const job = jobs.get(id);
      if (job && slots(current().state).some((slot) => slot.id === id)) show(job, state);
    },
    land(id, asset) {
      const job = jobs.get(id);
      // An answer for a picture that already left the text changes nothing.
      if (!job || !slots(current().state).some((slot) => slot.id === id)) return;
      if (job.picture) pictures.set(asset, job.picture);
      job.asset = asset;
      flush();
    },
    refuse(assets) {
      const view = current();
      for (const asset of assets) unusable.add(asset);
      // The draft save status already announces a 422. Keep this card local and quiet.
      // A selection that does not move still redraws the references.
      view.dispatch({ selection: view.state.selection });
    },
    reveal() {
      const view = current();
      const slot = slots(view.state)[0];
      const pos = slot?.pos ?? firstRefused(view.state);
      if (pos === undefined) return false;
      view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'center' }) });
      requestAnimationFrame(() => {
        if (disposed) return;
        const card = slot ? jobs.get(slot.id)?.card.dom
          : view.contentDOM.querySelector<HTMLElement>('[data-state="unusable"]');
        card?.scrollIntoView({ block: 'nearest' });
        card?.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
      });
      return true;
    },
    waiting: () => slots(current().state).length > 0,
    dispose() {
      disposed = true;
      clearTimeout(timer);
      paper.removeEventListener('dragover', outside);
      paper.removeEventListener('drop', outside);
      announcer.remove();
      chooser.remove();
      preparer.dispose();
      jobs.clear();
      pictures.clear();
    },
  };
}
