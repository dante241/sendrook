// The Update sheet as the UpdateAbout artboard shows it: Sendrook [NEW VERSION] offered over [VERSION], the
// artboard's release notes (Import and export, three bullets; Fixes, one bullet) and the automatic check on.
// The artboard draws a floating window on the desk, so the sheet sits as that window: at the top, the artboard
// window's width (600 px, kit `md` is 640) and at most the page, centred over the kit's dimmed backdrop. As
// that window it takes the window colour (the sheet's own is grey) and the room its title bar row (the traffic
// lights, 24 px) takes over the sheet's top edge: 12 px more. It fills the page height, as the window does.
import UpdateSheet from '../../lib/components/update/UpdateSheet.svelte';
import { phase, update } from '../../lib/stores/update';
import type { FixtureScreenModule } from '../fixture';

const NOTES = [
  '**Import and export**',
  '- Import Postman collections with environments and globals',
  '- Copy any request as code in 12 languages',
  '- Secrets are masked in every export',
  '**Fixes**',
  '- Header casing is kept exactly as typed',
].join('\n');

const WINDOW_CSS = `
.dim-win:has(> [data-testid='update-sheet']) { inset: 0; }
.sheet[data-testid='update-sheet'] {
  top: 0; width: calc(var(--s1) * 150); max-width: 100%; height: 100%; max-height: 100%;
  padding-block-start: var(--s3); background: var(--bg);
}
`;

export default {
  root: 'update-sheet',
  async setup(ctx) {
    // The settings store is not loaded here, so the box shows the switch's default: on.
    if (!document.getElementById('fixture-update-window')) {
      const style = document.createElement('style');
      style.id = 'fixture-update-window';
      style.textContent = WINDOW_CSS;
      document.head.append(style);
    }
    update.set({ version: '[NEW VERSION]', current_version: '[VERSION]', notes: NOTES, date: null });
    phase.set('available');
    ctx.mount(UpdateSheet, {});
  },
} satisfies FixtureScreenModule;
