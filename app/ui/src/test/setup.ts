import '@testing-library/svelte/vitest';

// jsdom gaps the app relies on (CodeMirror, the splitter, theme detection).

if (!window.matchMedia) {
  window.matchMedia = ((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addEventListener() {},
    removeEventListener() {},
    addListener() {},
    removeListener() {},
    dispatchEvent: () => false,
  })) as never;
}

if (!Element.prototype.setPointerCapture) {
  Element.prototype.setPointerCapture = () => {};
  Element.prototype.releasePointerCapture = () => {};
  Element.prototype.hasPointerCapture = () => false;
}

if (!Element.prototype.scrollIntoView) Element.prototype.scrollIntoView = () => {};

const emptyRect = () => new DOMRect(0, 0, 0, 0);
const emptyRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect ??= emptyRect;
Range.prototype.getClientRects ??= emptyRects;

if (!('ResizeObserver' in window)) {
  (window as unknown as { ResizeObserver: unknown }).ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
}

// jsdom has no editing commands. Stand in for the one the app uses the way WebKit runs it: `undo`
// takes the focused text field back to its value before the last input.
const textHistory = new WeakMap<EventTarget, string[]>();
document.addEventListener('focusin', (e) => {
  const el = e.target;
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) {
    if (!textHistory.has(el)) textHistory.set(el, [el.value]);
  }
});
document.addEventListener('input', (e) => {
  const el = e.target;
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement) textHistory.get(el)?.push(el.value);
});
document.execCommand ??= (command: string) => {
  const el = document.activeElement;
  const past = el ? textHistory.get(el) : undefined;
  if (command !== 'undo' || !past || past.length < 2) return false;
  past.pop();
  (el as HTMLInputElement).value = past.at(-1)!;
  return true;
};
