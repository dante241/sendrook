// The main window with `Post JSON` sent and the Assistant open on Claude with Agent on: "find the login request
// and try it" reviewed and sent, then each round continued, until the conversation is done. Three tool steps
// passed (the requests of the workspace listed, Login read, Login sent → 200) and the reply "Login returned
// 200.", the composer empty again and nothing focused.
import { get } from 'svelte/store';
import { tick } from 'svelte';
import { agentMode, assistantOpen, conversation, type Conversation } from '../../lib/stores/assistant';
import { AGENT_QUESTION, AGENT_ROUNDS, agentHandlers, assistantSettings } from '../fixture-data';
import { foldResponseHeaders, openMainWindow, shown, typeInto } from '../main-window';
import type { FixtureContext, FixtureScreenModule } from '../fixture';

/** Waits up to 3 s for the conversation to reach `done`. */
async function reached(done: (c: Conversation) => boolean): Promise<boolean> {
  for (let i = 0; i < 60; i++) {
    if (done(get(conversation))) return true;
    await new Promise((r) => setTimeout(r, 50));
  }
  return false;
}

/**
 * Asks the Agent demo's question, sends it and continues `continues` rounds; the conversation then waits for
 * Continue on the next round, or is done after the last one.
 */
export async function agentAsked(ctx: FixtureContext, continues: number): Promise<void> {
  ctx.data.settings = { ...ctx.data.settings, ai: assistantSettings() };
  ctx.mockIpc(agentHandlers(ctx.data.root));
  await openMainWindow(ctx, { send: true });
  await foldResponseHeaders();
  agentMode.set(true);
  assistantOpen.set(true);
  typeInto(await shown('[data-testid="assistant-question"]'), AGENT_QUESTION);
  await tick();
  (await shown('[data-testid="assistant-review"]'))?.click();
  (await shown('[data-testid="assistant-send"]'))?.click();
  for (let round = 1; round <= continues + 1; round++) {
    const last = round > AGENT_ROUNDS.length;
    const ok = await reached((c) => (last ? c.phase === 'done' : c.phase === 'awaiting_continue' && c.pending?.round === round + 1));
    if (!ok || round > continues) break;
    await tick();
    (await shown('[data-testid="assistant-agent-continue"]'))?.click();
  }
  // The mockups draw no focus ring.
  (document.activeElement as HTMLElement | null)?.blur();
  await tick();
}

export default {
  root: 'assistant-agent-step',
  setup: (ctx) => agentAsked(ctx, AGENT_ROUNDS.length),
} satisfies FixtureScreenModule;
