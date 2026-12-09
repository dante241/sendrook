// The Code snippet sheet for the open request in Python (requests): the languages on the left, the
// code on the right, Copy as the default action.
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

/** What the engine renders for a GET of `url` in Python (requests). */
function python(url: string): string {
  return [
    'import requests',
    '',
    'resp = requests.get(',
    `    "${url}",`,
    '    headers={',
    '        "Accept": "application/json",',
    '        "Authorization": "Bearer ***",',
    '    },',
    ')',
    'print(resp.status_code, resp.text)',
  ].join('\n');
}

export default {
  root: 'snippet-copy',
  async setup(ctx) {
    ctx.mockIpc({
      request_export_snippet: (a: { id: string; lang: string }) => {
        const url = ctx.data.requests[a.id]?.url ?? '';
        return { text: a.lang === 'python-requests' ? python(url) : `curl '${url}'`, warnings: [] };
      },
    });
    ctx.mount(App, {});
    await shown('req-tab-body');
    if (!availability('request-code').enabled) return;
    await executeCommand('request-code');
    (await shown('snippet-lang-python-requests'))?.click();
  },
} satisfies FixtureScreenModule;
