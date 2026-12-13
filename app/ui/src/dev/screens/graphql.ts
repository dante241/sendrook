// The main window on `Countries` (GraphQL), as the GraphQL artboard shows it: the sidebar with Demo and
// Protocols, `Countries` the one open request, run, with the countries endpoint's 200 answer, the
// schema loaded in the docs aside, browsed `Query › continent › Continent › countries › Country` with
// `capital` marked, and the completion open after `cap` with `capital` selected.
import { acceptCompletion, startCompletion } from '@codemirror/autocomplete';
import { EditorView } from '@codemirror/view';
import App from '../../App.svelte';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

const OPTION = '.cm-tooltip-autocomplete li[aria-selected="true"]';

/** Follows field `name` in the docs aside to its type, once the type is shown. */
async function follow(name: string, type: string): Promise<void> {
  await shown('.docs-aside [data-testid="graphql-docs-field"]');
  const link = Array.from(document.querySelectorAll<HTMLElement>('.docs-aside [data-testid="graphql-docs-field"] button')).find(
    (b) => b.textContent?.trim() === name,
  );
  link?.click();
  for (let i = 0; i < 60; i++) {
    if (document.querySelector('.docs-aside [data-testid="graphql-docs-crumb"][aria-current="page"]')?.textContent?.trim() === type) return;
    await new Promise((r) => setTimeout(r, 50));
  }
}

/** Puts the caret after `cap` and opens the completion, waiting for its selected option. */
async function complete(view: EditorView): Promise<void> {
  const line = view.state.doc.line(7);
  const end = line.from + line.text.indexOf('cap') + 'cap'.length;
  view.dispatch({ changes: { from: end, to: line.to }, selection: { anchor: end } });
  view.focus();
  startCompletion(view);
  await shown(OPTION);
}

export default {
  root: 'request-pane',
  async setup(ctx) {
    protocolWindow(ctx.data, ctx.data.ids.countries);
    ctx.data.response = ctx.data.protocols.graphqlResponse;
    ctx.data.responseBody = ctx.data.protocols.graphqlBody;
    ctx.mockIpc({});
    ctx.mount(App, {});
    (await shown('[data-testid="graphql-run"]'))?.click();
    await shown('[data-testid="resp-tab-body"]');
    // The docs aside (and with it the schema the completion reads) shows on a window as wide as the mockup's.
    const load = document.querySelector<HTMLElement>('.docs-aside [data-testid="graphql-docs-load"]');
    if (!load) return;
    load.click();
    await shown('[data-testid="graphql-docs-caption"]');
    await follow('continent', 'Continent');
    await follow('countries', 'Country');
    const host = await shown('[data-testid="graphql-editor"] .panel .cm-editor');
    const view = host && EditorView.findFromDOM(host);
    if (!view) return;
    // Taking `capital` once marks the field on the `Country` the docs show; then the caret goes back
    // after `cap` with the list open again, as the mockup shows it.
    await complete(view);
    acceptCompletion(view);
    await complete(view);
  },
} satisfies FixtureScreenModule;
