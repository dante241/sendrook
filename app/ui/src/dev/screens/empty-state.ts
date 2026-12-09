// The main window with a request open and nothing sent yet: the response pane shows its empty state
// with the send shortcut.
import App from '../../App.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'resp-empty',
  async setup(ctx) {
    ctx.mount(App, {});
  },
} satisfies FixtureScreenModule;
