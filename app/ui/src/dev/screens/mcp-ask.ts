// The main window asked by an MCP client to send `Post JSON` (unsaved edits, Staging): the Allow / Deny
// Alert with the request as it would go out, a curl whose token and secret header are masked.
import { mcpAsk } from '../../lib/stores/mcp-server';
import { mcpAskSample } from '../fixture-data';
import { openMainWindow } from '../main-window';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'mcp-ask-alert',
  async setup(ctx) {
    await openMainWindow(ctx, { send: true });
    mcpAsk.set(mcpAskSample());
  },
} satisfies FixtureScreenModule;
