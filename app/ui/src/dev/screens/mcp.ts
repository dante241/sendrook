// The main window on `Local tools` (MCP), as the McpClient artboard shows it: the sidebar with Demo and
// Protocols, `Local tools` the one open request, connected to `files-mcp` over stdio (its handshake and
// JSON-RPC log played on `session://<tab>`), the Tools list with `search_files` selected and called with
// the saved arguments, its result shown and the `tools/call` line selected in the log.
import { tick } from 'svelte';
import App from '../../App.svelte';
import { calls, emitEvent } from '../../test/ipc-mock';
import { protocolWindow } from '../fixture-data';
import { shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'request-pane',
  async setup(ctx) {
    const { tools } = ctx.data.ids;
    const { server, log } = ctx.data.protocols.mcp;
    protocolWindow(ctx.data, tools);
    ctx.mockIpc({});
    ctx.mount(App, {});
    // The editor draws its controls with itself, so they are looked up once it shows.
    const control = (selector: string) => document.querySelector<HTMLElement>(`[data-testid="mcp-editor"] ${selector}`);
    await shown('[data-testid="mcp-editor"]');
    // Connect listens on `session://<tab>` before `session_open`; the events follow it.
    control('[data-testid="mcp-connect"]')?.click();
    // Connect starts listening before `session_open`: the events wait for that call.
    for (let i = 0; i < 60 && calls('session_open').length === 0; i++) await new Promise((r) => setTimeout(r, 10));
    await tick();
    const event = `session://${tools}`;
    const [initialize, initialized, list, call, result] = log;
    for (const message of [initialize, initialized]) await emitEvent(event, { type: 'message', ...message });
    await emitEvent(event, { type: 'ready', server });
    await emitEvent(event, { type: 'message', ...list });
    await tick();
    const entry = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="mcp-entry"]')).find((e) => e.textContent?.includes('search_files'));
    entry?.click();
    await tick();
    control('[data-testid="mcp-call"]')?.click();
    for (const message of [call, result]) await emitEvent(event, { type: 'message', ...message });
    await tick();
    control(`[data-testid="mcp-log"] [data-testid="message-log-row"][data-seq="${call!.seq}"]`)?.click();
    // Neither the list nor the log keeps the focus: the artboard draws no ring.
    (document.activeElement as HTMLElement | null)?.blur();
    await tick();
  },
} satisfies FixtureScreenModule;
