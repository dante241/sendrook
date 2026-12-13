// The main window on `Countries` (GraphQL), as the GraphQL artboard shows it: the sidebar with Demo and
// Protocols, `Countries` the one open request, run, with the countries endpoint's 200 answer.
import App from '../../App.svelte';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    protocolWindow(ctx.data, ctx.data.ids.countries);
    ctx.data.response = ctx.data.protocols.graphqlResponse;
    ctx.data.responseBody = ctx.data.protocols.graphqlBody;
    ctx.mount(App, {});
    (await shown('[data-testid="send-button"]'))?.click();
    await shown('[data-testid="resp-tab-body"]');
  },
} satisfies FixtureScreenModule;
