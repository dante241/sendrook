// Design System page: foundations.
import { applyPlatform } from '../../lib/styles/appearance';
import DesignSystem from '../DesignSystem.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'ds-page',
  async setup(ctx) {
    // The artboards are macOS windows (retina hairlines, Tahoe metrics).
    applyPlatform(document.documentElement, 'macos');
    ctx.mount(DesignSystem, { page: 'foundations' });
  },
} satisfies FixtureScreenModule;
