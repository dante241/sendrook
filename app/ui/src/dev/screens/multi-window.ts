// The main window with `List users` sent, seen as a window in the background: inactive chrome
// (`data-window-inactive`), as when another Sendrook window has focus.
import main from './main';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'window',
  async setup(ctx) {
    await main.setup(ctx);
    document.documentElement.setAttribute('data-window-inactive', '');
  },
} satisfies FixtureScreenModule;
