// The Continue card of a round that ended waiting: titled "Send tool results to <provider>" with the same
// provider name as the first preview, the appended text, and Request details with the request JSON. Nothing
// is sent until Continue, which sends the carried preview on a new stream listened to first. An expired
// preview is rebuilt once with `ai_continue` and the card shows the new one, without a panel error. After
// Continue the card goes and the sent round keeps its own request JSON.
//
// | Topic          | Tests     |
// | card           | ac33_a_* |
// | continue       | ac33_b_* |
// | expired        | ac33_c_* |
// | after continue | ac33_d_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  CONV,
  P2,
  P2B,
  agent,
  agentAwaiting,
  arg,
  callCount,
  callsOf,
  closeAll,
  done,
  errorInfo,
  find,
  lastCall,
  one,
  order,
  requestJsons,
  sentPreviewId,
  settle,
  streamId,
  text,
  tr,
} from './helpers';

afterEach(closeAll);

const CLAUDE = () => tr('en', 'assistant-name-anthropic');

describe('AC-33.a card', () => {
  it('ac33_a_title_text_and_request_json', async () => {
    const card = await agentAwaiting();
    expect(text(card)).toContain(tr('en', 'assistant-agent-review-title', { provider: CLAUDE() }));
    expect(text(card)).toContain('Send tool results to Claude');
    expect(tr('en', 'assistant-preview-before', { provider: CLAUDE() })).toBe('What will be sent to Claude');
    expect((await find('assistant-agent-review-text', card)).textContent).toBe(P2.appended_text);
    const jsons = await requestJsons(card);
    expect(jsons).toContain(P2.body_text);
  });
});

describe('AC-33.b continue', () => {
  it('ac33_b_nothing_is_sent_before_continue', async () => {
    await agentAwaiting();
    await settle(80);
    expect(callCount('ai_send')).toBe(1);
  });

  it('ac33_b_continue_sends_the_carried_preview_on_a_listened_stream', async () => {
    const card = await agentAwaiting();
    const continueBtn = await find('assistant-agent-continue', card);
    expect(text(continueBtn)).toBe('Continue');
    await fireEvent.click(continueBtn);
    await waitFor(() => expect(callCount('ai_send')).toBe(2));
    await settle();
    expect(callCount('ai_send')).toBe(2);
    const call = lastCall('ai_send');
    expect(arg(call, 'preview_id')).toBe('pv-2');
    const id = await streamId();
    expect(arg(call, 'stream_id')).toBe(id);
    expect(await sentPreviewId()).toBe('pv-2');
    const listenAt = order.indexOf(`listen:ai://${id}`);
    expect(listenAt, JSON.stringify(order)).toBeGreaterThanOrEqual(0);
    expect(listenAt).toBeLessThan(order.lastIndexOf('ai_send'));
    expect(Object.keys(call).sort()).toEqual(['previewId', 'streamId']);
  });
});

describe('AC-33.c expired', () => {
  it('ac33_c_expired_preview_is_rebuilt_once', async () => {
    const card = await agentAwaiting();
    agent.sendErrors.push(errorInfo('ai.preview_expired'));
    await fireEvent.click(await find('assistant-agent-continue', card));
    await waitFor(() => expect(callCount('ai_continue')).toBe(1));
    expect(arg(lastCall('ai_continue'), 'conversation_id')).toBe(CONV);
    await waitFor(() => expect(one('assistant-agent-review-text')?.textContent).toBe(P2B.appended_text));
    await settle(60);
    expect(callCount('ai_continue')).toBe(1);
    expect(callCount('ai_send')).toBe(2);
    expect(one('assistant-error')).toBeNull();
  });

  it('ac33_c_continue_after_rebuild_sends_the_new_preview', async () => {
    const card = await agentAwaiting();
    agent.sendErrors.push(errorInfo('ai.preview_expired'));
    await fireEvent.click(await find('assistant-agent-continue', card));
    await waitFor(() => expect(one('assistant-agent-review-text')?.textContent).toBe(P2B.appended_text));
    await fireEvent.click(await find('assistant-agent-continue'));
    await waitFor(() => expect(callCount('ai_send')).toBe(3));
    expect(callsOf('ai_send').map((c) => arg(c, 'preview_id'))).toEqual(['pv-1', 'pv-2', 'pv-2b']);
  });
});

describe('AC-33.d after continue', () => {
  it('ac33_d_card_goes_and_the_round_keeps_its_preview', async () => {
    const card = await agentAwaiting();
    await fireEvent.click(await find('assistant-agent-continue', card));
    await waitFor(() => expect(callCount('ai_send')).toBe(2));
    await waitFor(() => expect(one('assistant-agent-review')).toBeNull());
    await done();
    const jsons = await requestJsons();
    expect(jsons).toContain(P2.body_text);
  });
});
