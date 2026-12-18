// The Agent demo after its first round: the requests of the workspace listed, and round 2 waiting for Continue
// on its card, which shows the tool result it would send to Claude.
import { agentAsked } from './assistant-agent';
import type { FixtureScreenModule } from '../fixture';

export default {
  root: 'assistant-agent-review',
  setup: (ctx) => agentAsked(ctx, 0),
} satisfies FixtureScreenModule;
