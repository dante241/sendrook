// The Code snippet sheet for `Post JSON` in cURL: the languages on the left, the code with the auth
// redacted on the right, Copy as the default action; the response behind shows its Sent tab.
import { availability, executeCommand } from '../../lib/commands';
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

/** What the engine renders for `Post JSON`, by language; the others fall back to cURL. */
function snippets(body: string): Record<string, string[]> {
  return {
    curl: [
      "curl -X POST 'https://httpbin.org/post' \\",
      "  -H 'Content-Type: application/json' \\",
      "  -H 'X-Tenant: cv' \\",
      "  -H 'Authorization: Bearer ***' \\",
      `  --data-raw '${body}'`,
    ],
    'python-requests': [
      'import requests',
      '',
      'resp = requests.post(',
      '    "https://httpbin.org/post",',
      '    headers={',
      '        "Content-Type": "application/json",',
      '        "X-Tenant": "cv",',
      '        "Authorization": "Bearer ***",',
      '    },',
      `    data='${body}',`,
      ')',
      'print(resp.status_code, resp.text)',
    ],
  };
}

export default {
  root: 'snippet-copy',
  async setup(ctx) {
    const body = JSON.stringify({ name: 'Sendrook', email: 'team@example.com', roles: ['admin', 'editor'], ownerId: 42, active: true });
    const all = snippets(body);
    ctx.mockIpc({
      request_export_snippet: (a: { lang: string }) => ({ text: (all[a.lang] ?? all.curl).join('\n'), warnings: [] }),
    });
    await openMainWindow(ctx, { send: true, response: 'sent' });
    if (!availability('request-code').enabled) return;
    await executeCommand('request-code');
  },
} satisfies FixtureScreenModule;
