// The main window with the MCP server's Activity sheet open over it: seven recent tool calls from two
// clients, one of each outcome (ok, denied, timed out, error), one call without a workspace and one
// request whose long name ends in an ellipsis.
import { mcpActivityOpen } from '../../lib/stores/mcp-server';
import { mcpActivityRows } from '../fixture-data';
import { openMainWindow, shown } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'mcp-activity-sheet',
  async setup(ctx) {
    // The window reads the activity at boot.
    ctx.mockIpc({ mcp_server_activity: () => mcpActivityRows() });
    await openMainWindow(ctx, { send: true });
    mcpActivityOpen.set(true);
    await shown('[data-testid="mcp-activity-row"]');
  },
} satisfies FixtureScreenModule;
