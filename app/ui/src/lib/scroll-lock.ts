/**
 * Holds the document of a window at its origin. The window chrome (traffic-light row, request tabs,
 * status bar) is laid out to the viewport and only the scrollers inside it move; CSS keeps the document
 * from overflowing, but the viewport can still be scrolled from script (a focus or `scrollIntoView`
 * reaching past the panes), so any such scroll is taken back at once. Returns the undo.
 */
export function lockDocumentScroll(win: Window = window): () => void {
  const reset = () => {
    if (win.scrollX !== 0 || win.scrollY !== 0) win.scrollTo(0, 0);
  };
  win.addEventListener('scroll', reset, { passive: true });
  reset();
  return () => win.removeEventListener('scroll', reset);
}
