// Sending and streaming. Send registers the `ai://<streamId>` listener before it calls `ai_send` with the
// preview id and that stream id. Deltas grow the reply bubble; while the stream runs Stop replaces Send and
// calls `ai_cancel` with the stream id. `done` shows the segments and the preview summary turns into "What
// was sent to Claude"; `failed` shows the translated sentence of its code. Closing the panel mid-stream
// cancels it. Reply text is text: markup in it never becomes elements.
//
// | Clause  | Tests |
// | AC-25.a | ac25_a_* |
// | AC-25.b | ac25_b_* |
// | AC-25.c | ac25_c_* |
// | AC-25.d | ac25_d_* |
// | AC-25.e | ac25_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  QUESTION,
  REPLY_TEXT,
  aiResult,
  anthropicPreview,
  arg,
  callCount,
  closeAll,
  codeText,
  delta,
  done,
  errorInfo,
  failed,
  find,
  lastCall,
  one,
  openMain,
  openPanel,
  order,
  review,
  send,
  settle,
  summaryOf,
  text,
  toggleShortcut,
  tr,
} from './helpers';

afterEach(closeAll);

async function streaming(): Promise<string> {
  await openMain();
  await openPanel();
  await review();
  return send();
}

describe('AC-25.a listener first', () => {
  it('ac25_a_listener_registered_before_ai_send_with_preview_and_stream_ids', async () => {
    const id = await streaming();
    expect(id).not.toBe('');
    const sendAt = order.indexOf('ai_send');
    const listenAt = order.indexOf(`listen:ai://${id}`);
    expect(sendAt, JSON.stringify(order)).toBeGreaterThanOrEqual(0);
    expect(listenAt, JSON.stringify(order)).toBeGreaterThanOrEqual(0);
    expect(listenAt).toBeLessThan(sendAt);
    const call = lastCall('ai_send');
    expect(arg(call, 'preview_id')).toBe(anthropicPreview().preview_id);
    expect(arg(call, 'stream_id')).toBe(id);
    expect(Object.keys(call).sort()).toEqual(['previewId', 'streamId']);
  });

  it('ac25_a_each_send_uses_a_new_stream_id', async () => {
    const first = await streaming();
    await done();
    await review(QUESTION, false);
    await waitFor(() => expect(callCount('ai_prepare')).toBe(2));
    await waitFor(() => expect(one('assistant-send')).not.toBeNull());
    const second = await send();
    expect(callCount('ai_send')).toBe(2);
    expect(second).not.toBe(first);
    expect(order.indexOf(`listen:ai://${second}`)).toBeLessThan(order.lastIndexOf('ai_send'));
  });
});

describe('AC-25.b deltas and done', () => {
  it('ac25_b_deltas_join_in_the_reply_bubble', async () => {
    await streaming();
    await delta('Hel');
    await delta('lo');
    await waitFor(() => expect(text(one('assistant-bubble-reply'))).toContain('Hello'));
  });

  it('ac25_b_done_shows_segments_and_the_past_tense_summary', async () => {
    await streaming();
    await delta(REPLY_TEXT);
    await done(aiResult());
    await waitFor(() => expect(text(one('assistant-bubble-reply'))).toContain(REPLY_TEXT));
    await find('assistant-artifact');
    const preview = await find('assistant-preview');
    await waitFor(() => expect(summaryOf(preview)).toBe(tr('en', 'assistant-preview-after', { provider: tr('en', 'assistant-name-anthropic') })));
    expect(summaryOf(preview)).toBe('What was sent to Claude');
    expect(text(one('assistant-bubble-user'))).toContain(QUESTION);
  });
});

describe('AC-25.c stop', () => {
  it('ac25_c_stop_replaces_send_while_streaming_and_cancels_the_stream', async () => {
    const id = await streaming();
    await delta('Hel');
    const stop = await find('assistant-stop');
    expect(one('assistant-send')).toBeNull();
    expect(text(stop)).toBe(tr('en', 'assistant-stop'));
    await fireEvent.click(stop);
    await waitFor(() => expect(callCount('ai_cancel')).toBe(1));
    expect(arg(lastCall('ai_cancel'), 'stream_id')).toBe(id);
    await waitFor(() => expect(one('assistant-stop')).toBeNull());
  });
});

describe('AC-25.d failed', () => {
  it('ac25_d_failed_shows_the_translated_code', async () => {
    await streaming();
    await failed(errorInfo('ai.key_invalid'));
    const err = await find('assistant-error');
    expect(text(err)).toBe(codeText('en', 'ai.key_invalid'));
    expect(text(err)).toBe('The provider rejected the API key.');
    expect(one('assistant-stop')).toBeNull();
  });
});

describe('AC-25.e edges', () => {
  it('ac25_e_closing_the_panel_mid_stream_cancels', async () => {
    const id = await streaming();
    await delta('Hel');
    toggleShortcut();
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    await waitFor(() => expect(callCount('ai_cancel')).toBe(1));
    expect(arg(lastCall('ai_cancel'), 'stream_id')).toBe(id);
  });

  it('ac25_e_markup_in_the_reply_stays_text', async () => {
    const markup = '<img src=x onerror="window.__pwned = 1"> and **bold** <script>window.__pwned = 2</script>';
    await streaming();
    await delta(markup);
    await done(aiResult([], markup));
    await settle(60);
    const panel = await find('assistant-panel');
    expect(panel.querySelector('img')).toBeNull();
    expect(panel.querySelector('script')).toBeNull();
    expect(text(one('assistant-bubble-reply'))).toContain('<img src=x onerror="window.__pwned = 1">');
    expect((window as unknown as Record<string, unknown>).__pwned).toBeUndefined();
  });
});
