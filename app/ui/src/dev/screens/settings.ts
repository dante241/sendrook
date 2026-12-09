// The settings window on General: the sections with their search field in the sidebar and the
// General pane (request defaults, data folder) on the right.
import SettingsWindow from '../../SettingsWindow.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'settings-window',
  async setup(ctx) {
    ctx.mount(SettingsWindow, {});
  },
} satisfies FixtureScreenModule;
