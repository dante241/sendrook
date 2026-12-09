// Design System page: controls.
import DesignSystem from '../DesignSystem.svelte';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'ds-page',
  async setup(ctx) {
    ctx.mount(DesignSystem, { page: 'controls' });
  },
} satisfies FixtureScreenModule;
