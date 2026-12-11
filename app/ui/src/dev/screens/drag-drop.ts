// The DragDrop artboard: the main window on its Headers response tab while the sidebar's `Update user`
// row is dragged (HTML5) over `List users`, and a file from Finder hovers over the window: the
// "Drop to import" overlay names it, nothing is parsed until it is dropped (D6).
import { EditorView } from '@codemirror/view';
import { setDropBackend, type DropEvent } from '../../lib/import/drop';
import { focusUrl, openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const row = (id: string) => shown(`[data-testid="tree-row"][data-id="${id}"]`);

/** A drag event as the browser fires it (a plain event where the DOM has no `DragEvent`, as in jsdom). */
function dragEvent(type: 'dragstart' | 'dragover', dataTransfer: DataTransfer | null): Event {
  const init = { bubbles: true, cancelable: true };
  if (typeof DragEvent === 'function' && dataTransfer) return new DragEvent(type, { ...init, dataTransfer });
  return new Event(type, init);
}

export default {
  root: 'drop-overlay',
  async setup(ctx) {
    let drag = null as ((e: DropEvent) => void) | null;
    setDropBackend(async (handler) => {
      drag = handler;
      return () => {};
    });
    await openMainWindow(ctx, { send: true, response: 'headers' });
    // As `main`: the body caret after `"Sendrook",` (Ln 2, Col 22) and the URL field focused.
    const body = document.querySelector<HTMLElement>('[data-testid="body-editor"] .cm-editor');
    const view = body && EditorView.findFromDOM(body);
    if (view) view.dispatch({ selection: { anchor: view.state.doc.line(2).to } });
    focusUrl();
    const [from, over] = [await row(ctx.data.ids.update), await row(ctx.data.ids.list)];
    const dataTransfer = typeof DataTransfer === 'function' ? new DataTransfer() : null;
    from?.dispatchEvent(dragEvent('dragstart', dataTransfer));
    over?.dispatchEvent(dragEvent('dragover', dataTransfer));
    drag?.({ type: 'enter', paths: ctx.data.importPreview.hovered });
  },
} satisfies FixtureScreenModule;
