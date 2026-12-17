// What `Sheet` and `Alert` share as modal surfaces: focus starts on the first control, Tab and
// Shift+Tab cycle inside, Esc closes the innermost one, the rest of the page is inert while it is
// open, and closing gives focus back to the element that had it (or, when that one is gone, into
// the window).

/** Open modals, innermost last: only the innermost one answers Esc and Tab. */
const stack: symbol[] = [];

/** Whether a `Sheet` or `Alert` is open in this window (something that must wait for it checks this). */
export function modalOpen(): boolean {
  return stack.length > 0;
}

const FOCUSABLE = 'button, [href], input, select, textarea, [tabindex]:not([tabindex="-1"])';

/** Controls Tab can reach inside `root`: not disabled, not under `hidden` or `inert`, not taken out of
 *  the Tab order (`tabindex="-1"`, as the unpressed options of a Segmented). */
export const reachable = (root: Element) =>
  Array.from(root.querySelectorAll<HTMLElement>(FOCUSABLE)).filter(
    (el) => el.getAttribute('tabindex') !== '-1' && !el.matches(':disabled') && !el.closest('[hidden], [inert]'),
  );

/** Makes every sibling of `root` and of each of its ancestors inert; returns the undo. */
function inertOutside(root: HTMLElement): () => void {
  const changed: HTMLElement[] = [];
  for (let node: HTMLElement | null = root; node && node !== document.body; node = node.parentElement) {
    for (const sibling of node.parentElement?.children ?? []) {
      if (sibling === node || !(sibling instanceof HTMLElement) || sibling.hasAttribute('inert')) continue;
      sibling.setAttribute('inert', '');
      changed.push(sibling);
    }
  }
  return () => changed.forEach((el) => el.removeAttribute('inert'));
}

/**
 * Runs `box` (inside the dimmed `layer`) as a modal until the returned function is called.
 * `onclose` answers Esc. Call it from `onMount` and return its result.
 */
export function holdModal(layer: HTMLElement, box: HTMLElement, onclose: () => void): () => void {
  const previous = document.activeElement as HTMLElement | null;
  const me = Symbol('modal');
  stack.push(me);
  const restore = inertOutside(layer);
  (reachable(box)[0] ?? box).focus();

  // Capture phase: the modal answers Esc before the app's shortcuts and keeps Tab inside itself.
  const onKey = (e: KeyboardEvent) => {
    if (stack.at(-1) !== me) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === 'Tab') {
      const all = reachable(box);
      if (all.length === 0) return;
      const first = all[0];
      const last = all[all.length - 1];
      const at = document.activeElement;
      const inside = at !== box && box.contains(at);
      if (e.shiftKey && (!inside || at === first)) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (!inside || at === last)) {
        e.preventDefault();
        first.focus();
      }
    }
  };
  window.addEventListener('keydown', onKey, true);
  return () => {
    window.removeEventListener('keydown', onKey, true);
    stack.splice(stack.indexOf(me), 1);
    restore();
    // The opener may be gone (its row was deleted): fall back into the window.
    if (previous?.isConnected && !previous.closest('[inert]')) previous.focus();
    else {
      const chrome = document.querySelector<HTMLElement>('[data-testid="window"]');
      if (chrome) (reachable(chrome).find((el) => !layer.contains(el)) ?? chrome).focus();
    }
  };
}
