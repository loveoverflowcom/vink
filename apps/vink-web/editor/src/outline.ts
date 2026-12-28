import type { EditorHandle } from './editor';
import { outlineSelection, extractOutline, type OutlineSnapshot } from './markdown';

/** Owned only by a document view with an outline subscriber. */
export class DocumentOutline {
  private frame = 0;
  private last?: OutlineSnapshot;
  private json = '';

  constructor(private handle: EditorHandle, private publish: (json: string) => void) {}

  private emit(snapshot: OutlineSnapshot) {
    this.last = snapshot;
    const json = JSON.stringify(snapshot);
    if (json !== this.json) {
      this.json = json;
      this.publish(json);
    }
  }

  refresh() {
    this.cancelFrame();
    const { destroyed, format, generation, view } = this.handle;
    if (destroyed) return;
    const snapshot: OutlineSnapshot = format === 'markdown'
      ? extractOutline(view.state, generation, 8)
      : { status: 'ready', generation, items: [], title: '', activeFrom: null, words: 0, lineLevel: 0, titlePosition: false, safe: false };
    this.emit(snapshot);
    if (snapshot.status === 'partial') this.schedule();
  }

  schedule() {
    if (!this.frame && !this.handle.destroyed) {
      this.frame = requestAnimationFrame(() => this.refresh());
    }
  }

  selectionChanged() {
    if (this.last?.generation !== this.handle.generation) {
      this.refresh();
      return;
    }
    const selection = outlineSelection(this.handle.view.state, this.last.items);
    if (selection.activeFrom !== this.last.activeFrom || selection.lineLevel !== this.last.lineLevel ||
        selection.titlePosition !== this.last.titlePosition) this.emit({ ...this.last, ...selection });
  }

  cancelFrame() {
    if (this.frame) cancelAnimationFrame(this.frame);
    this.frame = 0;
  }
}
