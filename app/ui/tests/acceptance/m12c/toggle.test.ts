// The Agent chip in the panel header: off by default, labelled "Agent" with its tooltip, before the provider
// pop-up. Off, Review asks the one-shot assistant way (`agent: false`, no conversation) and there is no New conversation;
// on, the ask has `agent: true` and the next question carries the conversation id of the last preview. The
// chip is disabled while a stream runs or a Continue card waits, survives closing the panel, goes back to
// off on `resetAssistant()` and never writes settings.
//
// | Topic    | Tests     |
// | chip     | ac31_a_* |
// | off      | ac31_b_* |
// | on       | ac31_c_* |
// | disabled | ac31_d_* |
// | lifetime | ac31_e_* |

import { waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  CONV,
  agentAwaiting,
  agentStreaming,
  arg,
  ask,
  assistantStore,
  callCount,
  chipButton,
  closeAll,
  delta,
  done,
  find,
  isDisabled,
  lastCall,
  one,
  openAgentMain,
  openPanel,
  pressed,
  sendFirst,
  setAgent,
  settle,
  text,
  toggleShortcut,
  tr,
} from './helpers';

afterEach(closeAll);

async function panel(): Promise<HTMLElement> {
  await openAgentMain();
  return openPanel();
}

describe('AC-31.a chip', () => {
  it('ac31_a_chip_is_off_labelled_agent_with_tooltip', async () => {
    await panel();
    const chip = await find('assistant-agent');
    expect(await pressed()).toBe('false');
    expect(text(chip)).toBe('Agent');
    expect(text(chip)).toBe(tr('en', 'assistant-agent-toggle'));
    const titled = chip.getAttribute('title') ?? chipButton(chip).getAttribute('title');
    expect(titled).toBe(tr('en', 'assistant-agent-toggle-tooltip'));
  });

  it('ac31_a_chip_comes_before_the_provider_popup', async () => {
    await panel();
    const chip = await find('assistant-agent');
    const provider = await find('assistant-provider');
    expect(chip.compareDocumentPosition(provider) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });
});

describe('AC-31.b off', () => {
  it('ac31_b_off_asks_without_agent_or_conversation', async () => {
    await panel();
    await ask();
    const a = arg(lastCall('ai_prepare'), 'ask');
    expect(a.agent).toBe(false);
    expect(a.conversation_id).toBeNull();
    expect(one('assistant-agent-new')).toBeNull();
  });
});

describe('AC-31.c on', () => {
  it('ac31_c_on_shows_new_conversation_and_asks_as_agent', async () => {
    await panel();
    await setAgent(true);
    expect(await pressed()).toBe('true');
    const nw = await find('assistant-agent-new');
    expect(text(nw)).toBe('New conversation');
    await ask();
    const a = arg(lastCall('ai_prepare'), 'ask');
    expect(a.agent).toBe(true);
    expect(a.conversation_id).toBeNull();
  });

  it('ac31_c_next_question_carries_the_conversation_id', async () => {
    await agentStreaming();
    await delta('Login returned 200.');
    await done();
    await ask('and now the logout one');
    expect(callCount('ai_prepare')).toBe(2);
    const a = arg(lastCall('ai_prepare'), 'ask');
    expect(a.agent).toBe(true);
    expect(a.conversation_id).toBe(CONV);
  });
});

describe('AC-31.d disabled', () => {
  it('ac31_d_disabled_while_streaming', async () => {
    await panel();
    await setAgent(true);
    await ask();
    expect(isDisabled(chipButton(await find('assistant-agent')))).toBe(false);
    await sendFirst();
    await waitFor(() => expect(isDisabled(chipButton(one('assistant-agent') as HTMLElement))).toBe(true));
  });

  it('ac31_d_disabled_while_continue_waits', async () => {
    await agentAwaiting();
    await waitFor(() => expect(isDisabled(chipButton(one('assistant-agent') as HTMLElement))).toBe(true));
  });
});

describe('AC-31.e lifetime', () => {
  it('ac31_e_state_survives_closing_the_panel', async () => {
    await panel();
    await setAgent(true);
    toggleShortcut();
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    await openPanel();
    expect(await pressed()).toBe('true');
    expect(callCount('settings_set')).toBe(0);
  });

  it('ac31_e_reset_assistant_turns_it_off_without_settings', async () => {
    await panel();
    await setAgent(true);
    const store = await assistantStore();
    store.resetAssistant();
    await settle();
    if (!one('assistant-panel')) await openPanel();
    await waitFor(async () => expect(await pressed()).toBe('false'));
    expect(callCount('settings_set')).toBe(0);
  });
});
