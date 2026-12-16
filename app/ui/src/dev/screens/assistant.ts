// The main window with `Post JSON` sent (the 200 echo, its `headers` object folded) and the Assistant open
// on Claude, as the Assistant artboard shows it: "Write assertions for this response" asked with the response
// body included, reviewed and sent; the reply's opening line and its three passing assertions, the context
// that was sent (two secrets masked) open under it, the composer empty again and nothing focused.
import { tick } from 'svelte';
import { assistantOpen } from '../../lib/stores/assistant';
import { ASSISTANT_QUESTION, assistantHandlers, assistantSettings } from '../fixture-data';
import { foldResponseHeaders, openMainWindow, shown, typeInto } from '../main-window';
import type { AiResult_Serialize } from '../../lib/bindings';
import type { FixtureContext, FixtureScreenModule } from '../fixture';

/** Asks the artboard's question with the body included, sends it and waits for `result`'s artifact card. */
export async function assistantAnswered(ctx: FixtureContext, result?: AiResult_Serialize): Promise<void> {
  ctx.data.settings = { ...ctx.data.settings, ai: assistantSettings() };
  ctx.mockIpc(assistantHandlers(result));
  await openMainWindow(ctx, { send: true });
  await foldResponseHeaders();
  assistantOpen.set(true);
  typeInto(await shown('[data-testid="assistant-question"]'), ASSISTANT_QUESTION);
  (await shown<HTMLInputElement>('[data-testid="assistant-include-body"]'))?.click();
  await tick();
  (await shown('[data-testid="assistant-review"]'))?.click();
  (await shown('[data-testid="assistant-send"]'))?.click();
  await shown('[data-testid="assistant-artifact"]');
  // The artboard draws no focus ring.
  (document.activeElement as HTMLElement | null)?.blur();
  await tick();
}

export default {
  root: 'assistant-artifact',
  setup: (ctx) => assistantAnswered(ctx),
} satisfies FixtureScreenModule;
