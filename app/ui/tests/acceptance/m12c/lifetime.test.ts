// How long an agent conversation lives in the panel. Stop cancels a running stream; Stop on a waiting card
// drops the card without sending or cancelling and keeps the conversation. New conversation ends it in the
// backend and empties the transcript. Closing and reopening the panel keeps bubbles, steps and the card;
// `resetAssistant()` clears them. A round-limit failure shows its sentence; closing the panel while a send
// waits for Allow cancels the stream once and the step ends stopped.
//
// | Topic                          | Tests     |
// | stop                           | ac34_a_* |
// | new conversation               | ac34_b_* |
// | panel reopen                   | ac34_c_* |
// | reset                          | ac34_d_* |
// | round limit                    | ac34_e_* |
// | close while waiting for Allow  | ac34_f_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  ASK_AGENT,
  C3_CALL,
  C3_CANCELLED,
  CONV,
  agent,
  agentAwaiting,
  agentStreaming,
  arg,
  ask,
  assistantStore,
  callCount,
  closeAll,
  codeText,
  delta,
  emit,
  emitEvent,
  end,
  errorInfo,
  failed,
  find,
  lastCall,
  one,
  openPanel,
  pushAsk,
  setAgent,
  settle,
  stepIn,
  stepSummary,
  steps,
  text,
  toggleShortcut,
} from './helpers';

afterEach(closeAll);

describe('AC-34.a stop', () => {
  it('ac34_a_stop_while_streaming_cancels', async () => {
    const id = await agentStreaming();
    await delta('Look');
    await fireEvent.click(await find('assistant-stop'));
    await waitFor(() => expect(callCount('ai_cancel')).toBe(1));
    expect(arg(lastCall('ai_cancel'), 'stream_id')).toBe(id);
  });

  it('ac34_a_stop_on_the_card_drops_it_and_keeps_the_conversation', async () => {
    await agentAwaiting();
    await fireEvent.click(await find('assistant-stop'));
    await waitFor(() => expect(one('assistant-agent-review')).toBeNull());
    await settle(60);
    expect(callCount('ai_send')).toBe(1);
    expect(callCount('ai_cancel')).toBe(0);
    await ask('try the logout one');
    expect(arg(lastCall('ai_prepare'), 'ask').conversation_id).toBe(CONV);
  });
});

describe('AC-34.b new conversation', () => {
  it('ac34_b_new_ends_the_conversation_and_empties_the_transcript', async () => {
    await agentAwaiting();
    await fireEvent.click(await find('assistant-stop'));
    await waitFor(() => expect(one('assistant-agent-review')).toBeNull());
    await fireEvent.click(await find('assistant-agent-new'));
    await waitFor(() => expect(callCount('ai_conversation_end')).toBe(1));
    expect(arg(lastCall('ai_conversation_end'), 'conversation_id')).toBe(CONV);
    await waitFor(() => expect(one('assistant-bubble-reply')).toBeNull());
    expect(one('assistant-bubble-user')).toBeNull();
    expect(steps()).toHaveLength(0);
    await ask();
    expect(arg(lastCall('ai_prepare'), 'ask').conversation_id).toBeNull();
  });
});

describe('AC-34.c panel reopen', () => {
  it('ac34_c_bubbles_steps_and_card_survive_closing_the_panel', async () => {
    await agentAwaiting();
    toggleShortcut();
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    await openPanel();
    await find('assistant-agent-review');
    expect(text(await find('assistant-bubble-reply'))).toContain('Looking.');
    expect(one('assistant-bubble-user')).not.toBeNull();
    expect((await stepIn('list_collections', 'ok')).dataset.tool).toBe('list_collections');
  });
});

describe('AC-34.d reset', () => {
  it('ac34_d_reset_assistant_clears_the_conversation', async () => {
    await agentAwaiting();
    (await assistantStore()).resetAssistant();
    await settle();
    if (!one('assistant-panel')) await openPanel();
    await waitFor(() => expect(one('assistant-agent-review')).toBeNull());
    expect(one('assistant-bubble-reply')).toBeNull();
    expect(steps()).toHaveLength(0);
    await setAgent(true);
    await ask();
    expect(arg(lastCall('ai_prepare'), 'ask').conversation_id).toBeNull();
  });
});

describe('AC-34.e round limit', () => {
  it('ac34_e_round_limit_shows_its_sentence', async () => {
    await agentStreaming();
    await failed(errorInfo('ai.agent_round_limit', { max: '8' }));
    const err = await find('assistant-error');
    expect(text(err)).toBe('The assistant stopped after 8 steps. Ask again to continue.');
    expect(text(err)).toBe(codeText('en', 'ai.agent_round_limit', { max: '8' }));
  });
});

describe('AC-34.f close while waiting for Allow', () => {
  it('ac34_f_closing_the_panel_cancels_once_and_the_step_stops', async () => {
    const id = await agentStreaming();
    agent.onCancel = async () => {
      await emitEvent('mcp-server://ask-closed', { id: ASK_AGENT.id });
      await emit(C3_CANCELLED);
      await end({ type: 'cancelled', text: '' });
    };
    await emit(C3_CALL);
    await pushAsk(ASK_AGENT);
    await stepIn('send_request', 'waiting_allow');
    (await assistantStore()).assistantOpen.set(false);
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    await waitFor(() => expect(callCount('ai_cancel')).toBe(1));
    expect(arg(lastCall('ai_cancel'), 'stream_id')).toBe(id);
    await waitFor(() => expect(one('mcp-ask-alert')).toBeNull());
    await openPanel();
    const s = await stepIn('send_request', 'cancelled');
    expect(stepSummary(s)).toContain('Stopped');
    await settle(60);
    expect(callCount('ai_cancel')).toBe(1);
  });
});
