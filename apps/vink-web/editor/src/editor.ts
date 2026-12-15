// Shared CodeMirror 6 runtime. A mounted surface owns one view and its pending UI work.
import { history, defaultKeymap, historyKeymap, insertNewline } from '@codemirror/commands';
import { Compartment, EditorSelection, EditorState } from '@codemirror/state';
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
import { DocumentOutline } from './outline';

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
}

export interface EditorHandle {
  view: EditorView;
  destroyed: boolean;
  preset: EditorPreset;
  format: BodyFormat;
  outline?: DocumentOutline;
  dispose: () => void;
  generation: number;
  markdownCompartment: Compartment;
  syncPlaceholder: () => void;
  syncProgrammaticSelection: () => void;
  suppressChange: boolean;
}

const MOUNTED = 'vinkEditor';

export function createEditor(host: HTMLElement, options: EditorOptions): EditorHandle {
  if (host.dataset[MOUNTED]) {
    throw new Error('A Vink editor is already mounted in this host');
  }
  const preset = options.preset ?? 'document';
  const initialFormat: BodyFormat = options.format === 'markdown' ? 'markdown' : 'plain';
  const markdownCompartment = new Compartment();
  const handle = {
    destroyed: false,
    preset,
    format: initialFormat,
    generation: 1,
    suppressChange: false,
    markdownCompartment,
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
    hint.hidden = !text || handle.view.state.doc.length > 0;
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
    clearTimeout(compositionTimer);
    handle.outline?.cancelFrame();
    handle.outline = undefined;
    onChange = undefined;
    onComposition = undefined;
    onFormatState = undefined;
    handle.view.destroy();
    hint?.remove();
    hint = undefined;
    delete host.dataset[MOUNTED];
  };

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
      // Desktop scrolls the paper independently. A caret behind the top bar can still
      // be inside the window. Comment editors retain their viewport boundary.
      const paper = preset === 'document' ? host.closest('.vk-editor-paper')?.getBoundingClientRect() : null;
      const hidden = !coords || coords.top < Math.max(0, paper?.top ?? 0) ||
        coords.bottom > Math.min(window.innerHeight, paper?.bottom ?? window.innerHeight);
      if (hidden && scrollEnsureLeft > 0) {
        scrollEnsureLeft -= 1;
        handle.view.dispatch({ effects: EditorView.scrollIntoView(head) });
        ensureCaretVisible();
      } else {
        scrollEnsureLeft = 0;
      }
    });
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
        preset === 'comment' ? compactMarkdown.of(true) : [],
        markdownCompartment.of(initialFormat === 'markdown' ? markdownExtension : []),
        // Enter breaks the line without copying indentation: alternating poem indents stay
        // the writer's choice, as in a plain text field. Tab is left to focus navigation.
        keymap.of([
          {key: 'Mod-b', run: () => applyInlineFormat(handle, 'bold')},
          {key: 'Mod-i', run: () => applyInlineFormat(handle, 'italic')},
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
          focusSelection =
            update.view.hasFocus && !restoringFocus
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
          if (update.docChanged) {
            handle.syncPlaceholder();
            if (!handle.suppressChange) {
              onChange?.();
            }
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

/** Replaces the document and format after an explicit, server-acknowledged conversion. */
export function applyConvertedDocument(
  handle: EditorHandle,
  format: BodyFormat,
  text: string,
): void {
  if (handle.destroyed || handle.preset !== 'document' || handle.view.state.readOnly) return;
  const next: BodyFormat = format === 'markdown' ? 'markdown' : 'plain';
  handle.format = next;
  handle.generation += 1;
  handle.suppressChange = true;
  try {
    handle.view.dispatch({
      changes: { from: 0, to: handle.view.state.doc.length, insert: text },
      selection: EditorSelection.cursor(0),
      effects: handle.markdownCompartment.reconfigure(next === 'markdown' ? markdownExtension : []),
    });
    handle.syncProgrammaticSelection();
  } finally {
    handle.suppressChange = false;
  }
  handle.syncPlaceholder();
  handle.outline?.refresh();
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
