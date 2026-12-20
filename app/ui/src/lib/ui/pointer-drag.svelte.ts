// In-page drags follow the pointer, not HTML5 drag and drop: the desktop WebView hands every native drag
// to the window's file-drop handler, so `dragover` and `drop` never reach the page there.

/** How far the pointer moves from the press before the press is a drag. */
export const DRAG_SLOP_PX = 4;

export interface PointerDragHandlers {
  /** The pointer moved past the slop: the drag begins. */
  start?(e: PointerEvent): void;
  /** Every move once dragging; `under` is the element under the pointer. */
  move(e: PointerEvent, under: Element | null): void;
  /** Released while dragging. */
  drop(e: PointerEvent): void;
  /** The press is over: after `drop`, on Escape, on pointer cancel, or when the owner cancels it. */
  end(): void;
}

/** The element under the pointer (the move's target where the document has no layout, as in tests). */
export function elementUnder(e: PointerEvent): Element | null {
  return document.elementFromPoint?.(e.clientX, e.clientY) ?? (e.target as Element | null);
}

/** A release that ended a drag is no click. The browser sends that click in the release's own task, to the
 *  pressed element when the release lands back on it (else to an ancestor, which no row handles), so only a
 *  click inside `pressed` before the next task is dropped. */
let swallow: ((e: Event) => void) | null = null;

function stopSwallowing() {
  if (!swallow) return;
  window.removeEventListener('click', swallow, true);
  swallow = null;
}

function swallowReleaseClick(pressed: Node | null) {
  stopSwallowing();
  const fn = (e: Event) => {
    if (!pressed || !(e.target instanceof Node) || !pressed.contains(e.target)) return;
    stopSwallowing();
    e.stopPropagation();
    e.preventDefault();
  };
  swallow = fn;
  window.addEventListener('click', fn, true);
  setTimeout(() => swallow === fn && stopSwallowing());
}

/** Follows the press `down` (primary button only) until its release; returns a function that cancels it. */
export function pointerDrag(down: PointerEvent, handlers: PointerDragHandlers): () => void {
  if (down.button !== 0) return () => {};
  let dragging = false;
  let done = false;

  const finish = () => {
    if (done) return;
    done = true;
    window.removeEventListener('pointermove', onMove);
    window.removeEventListener('pointerup', onUp);
    window.removeEventListener('pointercancel', finish);
    window.removeEventListener('keydown', onKey, true);
    if (dragging) handlers.end();
  };
  const onMove = (e: PointerEvent) => {
    if (!dragging) {
      if (Math.hypot(e.clientX - down.clientX, e.clientY - down.clientY) < DRAG_SLOP_PX) return;
      dragging = true;
      handlers.start?.(e);
    }
    e.preventDefault();
    handlers.move(e, elementUnder(e));
  };
  const pressed = down.target as Node | null;
  const onUp = (e: PointerEvent) => {
    if (dragging) {
      swallowReleaseClick(pressed);
      handlers.drop(e);
    }
    finish();
  };
  const onKey = (e: KeyboardEvent) => {
    if (e.key !== 'Escape' || !dragging) return;
    e.preventDefault();
    e.stopPropagation();
    finish();
  };

  window.addEventListener('pointermove', onMove);
  window.addEventListener('pointerup', onUp);
  window.addEventListener('pointercancel', finish);
  window.addEventListener('keydown', onKey, true);
  return finish;
}

/** Reorder state of one list whose rows carry `data-reorder={index}`: where the dragged row would land. */
export class Reorder {
  from = $state<number | null>(null);
  at = $state<{ index: number; after: boolean } | null>(null);
  #cancel = () => {};
  readonly #move: (from: number, to: number) => void;

  constructor(move: (from: number, to: number) => void) {
    this.#move = move;
  }

  /** Starts following a press on row `index`'s handle; rows of the same list (`closest(list)`) are the targets. */
  press(e: PointerEvent, index: number, list = '[data-reorder-list]') {
    const root = (e.currentTarget as Element | null)?.closest(list);
    this.#cancel();
    this.#cancel = pointerDrag(e, {
      start: () => (this.from = index),
      move: (m, under) => {
        const row = under?.closest<HTMLElement>('[data-reorder]');
        if (!row || !root?.contains(row)) {
          this.at = null;
          return;
        }
        const rect = row.getBoundingClientRect();
        this.at = { index: Number(row.dataset.reorder), after: m.clientY > rect.top + rect.height / 2 };
      },
      drop: () => {
        const from = this.from;
        const at = this.at;
        if (from === null || !at) return;
        let to = at.after ? at.index + 1 : at.index;
        if (from < to) to -= 1;
        if (to !== from) this.#move(from, to);
      },
      end: () => {
        this.from = null;
        this.at = null;
      },
    });
  }

  /** Whether row `index` shows the drop line above (`before`) or below (`after`) it. */
  line(index: number, side: 'before' | 'after'): boolean {
    return this.from !== null && this.at?.index === index && this.at.after === (side === 'after');
  }

  cancel() {
    this.#cancel();
  }
}
