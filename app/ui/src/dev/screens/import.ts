// The Import sheet at its Review step: the `Shop API` Postman collection pasted in, its counts, the
// warning the preview found and where it will go.
import App from '../../App.svelte';
import { availability, executeCommand } from '../../lib/commands';
import type { FixtureScreenModule } from '../fixture';

/** The element `testid` once the app has rendered it (null after a few seconds). */
async function shown(testid: string): Promise<HTMLElement | null> {
  for (let i = 0; i < 60; i++) {
    const el = document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
    if (el) return el;
    await new Promise((r) => setTimeout(r, 50));
  }
  return null;
}

export default {
  root: 'import-step-review',
  async setup(ctx) {
    ctx.mount(App, {});
    await shown('tree-row');
    if (!availability('import-open').enabled) return;
    await executeCommand('import-open');
    const text = (await shown('import-text')) as HTMLTextAreaElement | null;
    if (!text) return;
    text.value = JSON.stringify({ info: { name: ctx.data.importPreview.name } });
    text.dispatchEvent(new Event('input', { bubbles: true }));
    (await shown('import-preview-text'))?.click();
  },
} satisfies FixtureScreenModule;
