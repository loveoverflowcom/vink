// Shared CodeMirror 6 runtime. A mounted surface owns one view and its pending UI work.
import { changeStructure } from "./structure";
import { undo, history, defaultKeymap, historyKeymap, insertNewline } from '@codemirror/commands';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView, keymap } from '@codemirror/view';
import {
  applyHeading as mdApplyHeading,
  applyInlineFormat as mdApplyInlineFormat,
  documentFormatState,
  markdownExtension,
  compactMarkdown,
  formatEdit,
  commentFormatEdit,
  commentFormatState,
  type CommentFormat,
} from './markdown';
import { documentSearch, openFind } from './search';
import { DocumentOutline } from './outline';
import { documentImages, type ImageEvent, type Images, type ImageState, type PreparedImage, type StoredPicture } from './images';

export type BodyFormat = 'plain' | 'markdown';
export type EditorPreset = 'document' | 'comment';

export interface EditorOptions {
  preset?: EditorPreset;
  readOnly?: boolean;
  onComposition?: (active: boolean) => void;
  /** Exact source owned by this surface. */
  text: string;
  /** Plain source or CommonMark Live Preview. The surface controls outline capability. */
  format?: BodyFormat;
  /** Element ids naming and describing the text box (the visible label and hint). */
  labelledBy: string;
  describedBy: string;
  /** Called after every change to the document, including IME composition updates. */
  onChange: () => void;
  /** Called when the Markdown AST outline or active heading changes. */
  onOutline?: (json: string) => void;
  /** Called when the document selection's active Markdown formatting bits change. */
  onFormatState?: (bits: number) => void;
  /**
   * Hint shown while a document body is empty, per format (#1008). It is an aria-hidden overlay
   * beside the contenteditable, so it is never source, never saved, never a title and never part
   * of the text box value that assistive technology reads.
   */
  placeholders?: Partial<Record<BodyFormat, string>>;
  /**
   * Accepts pictures in a writable document surface (#1219). Without it, or in any other preset,
   * pasted and dropped files keep CodeMirror's own handling.
   */
  onImage?: (id: number, event: ImageEvent) => void;
  /**
   * Images the App linked to the opened draft, drawn at their references in a writable document.
   * A draft surface passes it even when empty, so a refused reference can be marked.
   */
  pictures?: readonly StoredPicture[];
}

export interface EditorHandle {
  view: EditorView;
  destroyed: boolean;
  preset: EditorPreset;
  format: BodyFormat;
  outline?: DocumentOutline;
  images?: Images;
  dispose: () => void;
  generation: number;
  syncPlaceholder: () => void;
  syncProgrammaticSelection: () => void;
}

const MOUNTED = 'vinkEditor';

export function createEditor(host: HTMLElement, options: EditorOptions): EditorHandle {
  if (host.dataset[MOUNTED]) {
    throw new Error('A Vink editor is already mounted in this host');
  }
  const preset = options.preset ?? 'document';
  const initialFormat: BodyFormat = preset === 'document' || options.format === 'markdown' ? 'markdown' : 'plain';
  const handle = {
    destroyed: false,
    preset,
    format: initialFormat,
    generation: 1,
  } as EditorHandle;

  let focusSelection = EditorSelection.single(0);
  let focusEpoch = 0;
  let restoringFocus = false;
  let dispatchingRestore = false;
  let skipNextFocusRestore = false;
  let pointerDown = false;
  let scrollEnsureLeft = 0;
  let scrollFrame = 0;
  let focusFrame = 0;
  let compositionTimer = 0;
  const placeholders = preset === 'document' ? options.placeholders ?? {} : {};
  let hint: HTMLElement | undefined;
  handle.syncPlaceholder = () => {
    const text = placeholders[handle.format];
    if (handle.destroyed || (!text && !hint)) return;
    if (!hint) {
      hint = document.createElement('div');
      hint.className = 'vk-editor-placeholder';
      hint.setAttribute('aria-hidden', 'true');
      host.append(hint);
    }
    if (text && hint.textContent !== text) hint.textContent = text;
    // compositionstart hides it before the first composed character reaches the document.
    hint.hidden = !text || handle.view.state.doc.length > 0 || handle.images?.waiting() === true;
  };
  let onChange: EditorOptions['onChange'] | undefined = options.onChange;
  let onComposition = options.onComposition;
  let onFormatState = options.onFormatState;
  let lastFormatBits = -1;
  if (preset === 'document' && options.onOutline) {
    handle.outline = new DocumentOutline(handle, options.onOutline);
  }
  const syncFormatState = (view: EditorView) => {
    if (!onFormatState || handle.destroyed || handle.preset !== 'document') return;
    const bits = handle.format === 'markdown' ? documentFormatState(view.state) : 0;
    if (bits !== lastFormatBits) {
      lastFormatBits = bits;
      onFormatState(bits);
    }
  };

  const cancelFocusRestore = () => {
    if (focusFrame) cancelAnimationFrame(focusFrame);
    focusFrame = 0;
    focusEpoch++;
    restoringFocus = false;
  };

  handle.syncProgrammaticSelection = () => {
    cancelFocusRestore();
    focusSelection = handle.view.state.selection;
    skipNextFocusRestore = true;
  };

  handle.dispose = () => {
    cancelFocusRestore();
    cancelAnimationFrame(scrollFrame);
    viewport?.removeEventListener('resize', viewportResized);
    if (viewport) host.style.removeProperty('--vk-writing-obscured');
    clearTimeout(compositionTimer);
    handle.outline?.cancelFrame();
    handle.outline = undefined;
    handle.images?.dispose();
    handle.images = undefined;
    onChange = undefined;
    onComposition = undefined;
    onFormatState = undefined;
    handle.view.destroy();
    hint?.remove();
    hint = undefined;
    delete host.dataset[MOUNTED];
  };

  if (preset === 'document' && !options.readOnly && (options.onImage || options.pictures)) {
    handle.images = documentImages(host, () => handle.view, { onImage: options.onImage, stored: options.pictures });
  }
  const paper = preset === 'document' ? host.closest<HTMLElement>('.vk-editor-paper') : null;
  const viewport = preset === 'document' ? window.visualViewport : null;
  const toolbar = paper?.querySelector<HTMLElement>('.vk-md-toolbar');
  const toolbarInset = () => toolbar?.offsetHeight
    ? toolbar.offsetHeight + (parseFloat(getComputedStyle(toolbar).top) || 0) : 0;
  const ensureCaretVisible = () => {
    if (scrollFrame || scrollEnsureLeft <= 0 || handle.destroyed) return;
    scrollFrame = requestAnimationFrame(() => {
      scrollFrame = 0;
      if (handle.destroyed || !handle.view.hasFocus || restoringFocus) {
        scrollEnsureLeft = 0;
        return;
      }
      const head = handle.view.state.selection.main.head;
      const coords = handle.view.coordsAtPos(head);
      const bounds = paper?.getBoundingClientRect();
      const top = viewport?.offsetTop ?? 0;
      const bottom = top + (viewport?.height ?? window.innerHeight);
      const tools = host.querySelector('.cm-panels-top') ?? toolbar;
      const hidden = !coords || coords.top < Math.max(top, bounds?.top ?? 0, tools?.getBoundingClientRect().bottom ?? 0) ||
        coords.bottom > Math.min(bottom, bounds?.bottom ?? bottom);
      if (hidden && scrollEnsureLeft > 0) {
        scrollEnsureLeft -= 1;
        handle.view.dispatch({ effects: EditorView.scrollIntoView(head) });
        ensureCaretVisible();
      } else {
        scrollEnsureLeft = 0;
      }
    });
  };

  // Keyboard appearance can resize the visible area without any editor transaction.
  const viewportResized = () => {
    if (!viewport) return;
    // A keyboard may cover more than the normal tail space, leaving no scroll
    // range in which to reveal the last line. Zoom alone needs no extra padding.
    const covered = viewport.scale === 1 ? window.innerHeight - viewport.height : 0;
    if (covered > 0) host.style.setProperty('--vk-writing-obscured', covered + 'px');
    else host.style.removeProperty('--vk-writing-obscured');
    if (!handle.view.hasFocus) return;
    scrollEnsureLeft = 2;
    ensureCaretVisible();
  };

  handle.view = new EditorView({
    parent: host,
    state: EditorState.create({
      doc: options.text,
      extensions: [
        history(),
        options.readOnly ? [
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          // Commands such as insertNewline can dispatch even on a non-editable DOM node.
          EditorState.changeFilter.of(() => false),
        ] : [],
        preset === 'comment' ? compactMarkdown.of(true) : [
          documentSearch,
          EditorView.scrollMargins.of(() => ({top: (viewport?.offsetTop ?? 0) + toolbarInset()})),
        ],
        initialFormat === 'markdown' ? markdownExtension : [],
        handle.images?.extension ?? [],
        // Enter breaks the line without copying indentation: alternating poem indents stay
        // the writer's choice, as in a plain text field. Tab is left to focus navigation.
        keymap.of([
          {key: 'Mod-b', preventDefault: true, run: () => applyInlineFormat(handle, 'bold')},
          {key: 'Mod-i', preventDefault: true, run: () => applyInlineFormat(handle, 'italic')},
          {key: 'Mod-k', run: () => applyInlineFormat(handle, 'link')},
        ]),
        keymap.of([{ key: 'Enter', run: insertNewline }, ...defaultKeymap, ...historyKeymap]),
        EditorView.lineWrapping,
        // Native focus after a rail control or modal may place Chrome's DOM caret at the
        // beginning. Restore the selection owned by this same view before selectionchange
        // can adopt that transient caret. Mouse selection and explicit programmatic focus
        // still keep their intended point.
        EditorView.domEventHandlers({
          focus(_event, view) {
            if (pointerDown || skipNextFocusRestore) {
              skipNextFocusRestore = false;
              view.focus();
              return false;
            }
            const epoch = ++focusEpoch;
            restoringFocus = true;
            dispatchingRestore = true;
            try {
              view.dispatch({ selection: focusSelection });
            } finally {
              dispatchingRestore = false;
            }
            view.focus();
            if (focusFrame) cancelAnimationFrame(focusFrame);
            focusFrame = requestAnimationFrame(() => {
              focusFrame = requestAnimationFrame(() => {
                focusFrame = 0;
                if (handle.destroyed || epoch !== focusEpoch) return;
                if (view.hasFocus) {
                  dispatchingRestore = true;
                  try {
                    view.dispatch({ selection: focusSelection });
                  } finally {
                    dispatchingRestore = false;
                  }
                  view.focus();
                }
                restoringFocus = false;
                if (preset === 'document' && view.hasFocus) {
                  scrollEnsureLeft = 2;
                  ensureCaretVisible();
                }
              });
            });
            return false;
          },
        }),
        EditorView.domEventObservers({
          pointerdown() {
            pointerDown = true;
            cancelFocusRestore();
          },
          pointerup() {
            pointerDown = false;
          },
          pointercancel() {
            pointerDown = false;
          },
          compositionend(_event, view) {
            clearTimeout(compositionTimer);
            handle.syncPlaceholder();
            if (handle.format === 'markdown') {
              compositionTimer = window.setTimeout(() => {
                if (!handle.destroyed && !isComposing(handle)) {
                  view.dispatch({ selection: view.state.selection });
                  handle.outline?.refresh();
                }
              }, 30);
            }
            onComposition?.(false);
          },
          compositionstart() {
            clearTimeout(compositionTimer);
            if (hint) hint.hidden = true;
            cancelFocusRestore();
            onComposition?.(true);
          },
          blur() {
            cancelFocusRestore();
            pointerDown = false;
          },
          keydown() {
            cancelFocusRestore();
          },
        }),
        EditorView.contentAttributes.of({
          'aria-labelledby': options.labelledBy,
          'aria-describedby': options.describedBy,
          'aria-readonly': String(options.readOnly === true),
          lang: 'vi',
          spellcheck: 'false',
          autocorrect: 'off',
          autocapitalize: 'sentences',
        }),
        EditorView.updateListener.of((update) => {
          if (update.docChanged) {
            cancelFocusRestore();
            if (handle.outline) handle.generation += 1;
          } else if (
            update.selectionSet &&
            !dispatchingRestore &&
            (!update.state.selection.main.empty || update.state.selection.main.head !== 0)
          ) {
            cancelFocusRestore();
          }
          // Search moves the selection while the panel input owns DOM focus.
          const searchMove = update.transactions.some(tr => tr.isUserEvent('select.search') || tr.isUserEvent('input.replace'));
          focusSelection =
            searchMove || (update.view.hasFocus && !restoringFocus)
              ? update.state.selection
              : focusSelection.map(update.changes);
          if (
            update.view.hasFocus &&
            !restoringFocus &&
            update.transactions.some((tr) => tr.scrollIntoView)
          ) {
            scrollEnsureLeft = 2;
            ensureCaretVisible();
          }
          if (update.docChanged || handle.images) handle.syncPlaceholder();
          if (update.docChanged) {
            onChange?.();
            if (handle.format === 'markdown') {
              handle.outline?.schedule();
            }
          } else if (update.selectionSet && handle.format === 'markdown') {
            handle.outline?.selectionChanged();
          }
          if (update.docChanged || update.selectionSet || update.focusChanged) {
            syncFormatState(update.view);
          }
        }),
      ],
    }),
  });
  viewport?.addEventListener('resize', viewportResized);
  viewportResized();
  host.dataset[MOUNTED] = preset;
  handle.syncPlaceholder();
  try {
    if (initialFormat === 'markdown') handle.outline?.refresh();
    syncFormatState(handle.view);
  } catch (error) {
    destroyEditor(handle);
    throw error;
  }
  return handle;
}

export function destroyEditor(handle: EditorHandle): void {
  if (handle.destroyed) return;
  handle.destroyed = true;
  handle.dispose();
}

/** The text being written, exactly as held by the view (lines joined with `\n`). */
export function getText(handle: EditorHandle): string {
  return handle.view.state.doc.toString();
}

/** Focuses the text without scrolling the page; the selection kept by the state is restored. */
export function focusEditor(handle: EditorHandle): void {
  if (!handle.destroyed) handle.view.focus();
}

/** True while an input method is composing; a save shortcut then waits for the commit. */
export function isComposing(handle: EditorHandle): boolean {
  return handle.view.composing || handle.view.compositionStarted;
}

/** Opens the system's file dialog for pictures. False when this surface takes none. */
export function chooseImages(handle: EditorHandle): boolean {
  return handle.images?.choose() ?? false;
}

/** The bytes to upload for one picture, the same for every attempt. Never rejects. */
export function prepareImage(handle: EditorHandle, id: number): Promise<PreparedImage> {
  return handle.images?.prepare(id) ?? Promise.resolve({ status: 'cancelled' });
}

export function reportImage(handle: EditorHandle, id: number, state: ImageState): void {
  handle.images?.report(id, state);
}

/** The App issued an id: the picture becomes text, unless the author removed it meanwhile. */
export function landImage(handle: EditorHandle, id: number, asset: string): void {
  handle.images?.land(id, asset);
}

export function refuseImages(handle: EditorHandle, assets: readonly string[]): void {
  handle.images?.refuse(assets);
}

export function revealImage(handle: EditorHandle): boolean {
  return handle.images?.reveal() ?? false;
}

export function openDocumentSearch(handle: EditorHandle): boolean {
  return !handle.destroyed && handle.preset === 'document' && openFind(handle.view);
}

export function applyHeading(handle: EditorHandle, level: number): boolean {
  if (handle.destroyed || handle.preset !== 'document' || handle.format !== 'markdown' ||
      handle.view.state.readOnly || isComposing(handle)) return false;
  handle.syncProgrammaticSelection();
  const ok = mdApplyHeading(handle.view, level);
  if (ok) {
    handle.syncProgrammaticSelection();
    handle.outline?.refresh();
  }
  return ok;
}

export function applyInlineFormat(handle: EditorHandle, kind: string): boolean {
  if (handle.destroyed || handle.format !== 'markdown' || handle.view.state.readOnly || isComposing(handle)) return false;
  if ((kind === 'quote' || kind === 'list') && handle.preset === 'comment') {
    const { view } = handle;
    const { anchor, head } = view.state.selection.main;
    const edit = formatEdit(view.state.doc.toString(), anchor, head, kind);
    view.dispatch({changes: {from: edit.from, to: edit.to, insert: edit.insert},
      selection: EditorSelection.single(edit.anchor, edit.head), userEvent: 'input.format'});
    handle.syncProgrammaticSelection();
    view.focus();
    return true;
  }
  if (handle.preset === 'comment' && (kind === 'bold' || kind === 'italic' || kind === 'link')) {
    const {view} = handle, {anchor, head} = view.state.selection.main;
    const edit = commentFormatEdit(view.state.doc.toString(), anchor, head, kind);
    if (!edit) return false;
    handle.syncProgrammaticSelection();
    view.dispatch({changes:{from:edit.from,to:edit.to,insert:edit.insert},
      selection:EditorSelection.single(edit.anchor,edit.head),userEvent:'input.format'});
    handle.syncProgrammaticSelection();
    view.focus();
    return true;
  }
  if (kind !== 'bold' && kind !== 'italic' && kind !== 'link') return false;
  handle.syncProgrammaticSelection();
  const ok = mdApplyInlineFormat(handle.view, kind);
  if (ok) {
    handle.syncProgrammaticSelection();
    handle.outline?.refresh();
  }
  return ok;
}

export function editOutline(handle: EditorHandle, generation: number, action: string, from: number, value: string): boolean {
  if (handle.destroyed || !handle.outline || handle.format !== 'markdown' || handle.view.state.readOnly ||
      handle.generation !== generation || isComposing(handle)) return false;
  const ok = action === 'undo' ? undo(handle.view) : changeStructure(handle.view, action, from, value);
  if (ok) {
    handle.syncProgrammaticSelection();
    handle.outline.refresh();
  }
  return ok;
}

export function jumpToHeading(handle: EditorHandle, from: number, expectedGeneration: number): boolean {
  const { view } = handle;
  if (
    handle.destroyed || !handle.outline || handle.format !== 'markdown' || expectedGeneration !== handle.generation ||
    isComposing(handle) || from < 0 || from > view.state.doc.length
  ) return false;
  view.dispatch({
    selection: EditorSelection.cursor(view.state.doc.lineAt(from).to),
    effects: EditorView.scrollIntoView(from, { y: 'center' }),
  });
  handle.syncProgrammaticSelection();
  view.focus();
  return true;
}

/** Apply the same Comment commands without replacing a native editing session or its undo stack. */
export function applyNativeCommentFormat(field: HTMLTextAreaElement, kind: string): boolean {
  if (field.disabled || field.readOnly || !['bold', 'italic', 'link', 'quote', 'list'].includes(kind)) return false;
  const start = field.selectionStart, end = field.selectionEnd;
  const backwards = field.selectionDirection === 'backward';
  const edit = commentFormatEdit(field.value, backwards ? end : start, backwards ? start : end, kind as CommentFormat);
  if (!edit) return false;
  field.focus({preventScroll: true});
  field.setSelectionRange(edit.from, edit.to);
  if (!document.execCommand('insertText', false, edit.insert)) {
    field.setSelectionRange(start, end, backwards ? 'backward' : 'forward');
    return false;
  }
  field.setSelectionRange(Math.min(edit.anchor, edit.head), Math.max(edit.anchor, edit.head),
    edit.anchor > edit.head ? 'backward' : 'forward');
  return true;
}

/** Inspect the selection without changing its owning editor or history. */
export function getCommentFormatState(handle: EditorHandle): number {
  if (handle.destroyed || handle.preset !== 'comment' || handle.format !== 'markdown') return 0;
  const {anchor, head} = handle.view.state.selection.main;
  return commentFormatState(handle.view.state.doc.toString(), anchor, head);
}
export function getNativeCommentFormatState(field: HTMLTextAreaElement): number {
  return commentFormatState(field.value, field.selectionStart, field.selectionEnd);
}
