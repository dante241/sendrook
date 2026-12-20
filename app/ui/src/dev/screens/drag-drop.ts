// The DragDrop artboard: the main window on its Headers response tab while the sidebar's `Update user`
// row is dragged (with the pointer, held down) over `List users`, and a file from Finder hovers over the window: the
// "Drop to import" overlay names it, nothing is parsed until it is dropped (D6).
import { EditorView } from '@codemirror/view';
import { setDropBackend, type DropEvent } from '../../lib/import/drop';
import { focusUrl, openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const row = (id: string) => shown(`[data-testid="tree-row"][data-id="${id}"]`);

/** A pointer event at the middle of `el`, as the browser fires it. */
function pointer(type: 'pointerdown' | 'pointermove', el: Element, dx = 0): Event {
  const box = el.getBoundingClientRect();
  const at = { clientX: box.left + box.width / 2 + dx, clientY: box.top + box.height / 2 };
  return new PointerEvent(type, { bubbles: true, cancelable: true, pointerId: 1, button: 0, buttons: 1, ...at });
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
    // Past the drag threshold sideways, so the move also starts the drag where rows have no layout.
    if (from && over) {
      from.dispatchEvent(pointer('pointerdown', from, 40));
      over.dispatchEvent(pointer('pointermove', over));
    }
    drag?.({ type: 'enter', paths: ctx.data.importPreview.hovered });
  },
} satisfies FixtureScreenModule;
