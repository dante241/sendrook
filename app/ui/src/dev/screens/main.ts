// The main window with `Post JSON` open on its JSON body and sent: the response pane shows the 200
// echo with its `headers` object folded, the body caret after `"Sendrook",` (Ln 2, Col 22) and the URL
// field focused.
import { EditorView } from '@codemirror/view';
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const FOLDS = '[data-testid="response-body"] button.fold[aria-expanded="true"]';

export default {
  root: 'window',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    await shown(FOLDS);
    const headers = [...document.querySelectorAll<HTMLElement>(FOLDS)].find((b) => b.parentElement?.textContent?.includes('"headers"'));
    headers?.click();
    const body = document.querySelector<HTMLElement>('[data-testid="body-editor"] .cm-editor');
    const view = body && EditorView.findFromDOM(body);
    if (view) view.dispatch({ selection: { anchor: view.state.doc.line(2).to } });
    // The mockup shows the URL field focused.
    document.querySelector<HTMLInputElement>('[data-testid="url-input"]')?.focus();
  },
} satisfies FixtureScreenModule;
