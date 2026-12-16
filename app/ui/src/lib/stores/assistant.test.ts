// The send lifecycle of the Assistant store over the IPC double: the `ai://<stream>` listener outlives an
// `ai_send` that returns before the stream's last event, a refused send with no event ends the turn failed,
// and Stop asked before the engine registered the stream still cancels it.

import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, listenerTargets, mockCommands } from '../../test/ipc-mock';
import { exchange, LAST_EVENT_GRACE_MS, resetAssistant, review, send, stop } from './assistant';

type Json = Record<string, any>;

const ASK = { request_id: null, snapshot_id: null, include_body: false, include_error: false, question: 'Why?', locale: 'en' };
const PREVIEW = {
  preview_id: 'pv-1',
  provider: 'ollama',
  model: 'llama3.2',
  endpoint: 'http://127.0.0.1:11434/api/chat',
  headers: [],
  context_text: '',
  body_text: '{}',
  masked_count: 0,
  bytes: 2,
};
const RESULT = { text: 'Hi', segments: [{ type: 'text', text: 'Hi' }], warnings: [] };

const streamOf = () => (calls('ai_send') as Json[])[0]?.streamId as string;

beforeEach(() => {
  resetAssistant();
});

afterEach(() => {
  vi.useRealTimers();
  resetAssistant();
});

async function reviewed(handlers: Json): Promise<void> {
  mockCommands({ ai_prepare: () => PREVIEW, ...handlers });
  await review(ASK);
  expect(get(exchange)?.phase).toBe('review');
}

describe('assistant send', () => {
  it('keeps listening after ai_send returns before the done event, and shows the result', async () => {
    await reviewed({ ai_send: () => null });
    await send();
    const stream = streamOf();
    expect(get(exchange)?.phase).toBe('streaming');
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(1);

    await emitEvent(`ai://${stream}`, { type: 'delta', text: 'Hi' });
    await emitEvent(`ai://${stream}`, { type: 'done', result: RESULT });
    expect(get(exchange)).toMatchObject({ phase: 'done', reply: 'Hi', result: RESULT });
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(0);
  });

  it('a stream with no last event after ai_send returned ends cancelled with its text once the grace passes', async () => {
    await reviewed({ ai_send: () => null });
    vi.useFakeTimers();
    await send();
    const stream = streamOf();
    await emitEvent(`ai://${stream}`, { type: 'delta', text: 'Hel' });
    vi.advanceTimersByTime(LAST_EVENT_GRACE_MS - 1);
    expect(get(exchange)?.phase).toBe('streaming');
    vi.advanceTimersByTime(1);
    expect(get(exchange)).toMatchObject({ phase: 'cancelled', reply: 'Hel' });
    expect(listenerTargets(`ai://${stream}`)).toHaveLength(0);
  });

  it('ai_send refused with no event ends the turn failed with its error', async () => {
    await reviewed({
      ai_send: () => {
        throw { code: 'ai.busy', message: 'busy', detail: {} };
      },
    });
    await send();
    expect(get(exchange)).toMatchObject({ phase: 'failed', error: { code: 'ai.busy' } });
    expect(listenerTargets(`ai://${streamOf()}`)).toHaveLength(0);
  });

  it('Stop before ai_send was called sends nothing and ends the turn cancelled', async () => {
    await reviewed({ ai_send: () => null, ai_cancel: () => true });
    const sending = send();
    expect(get(exchange)?.phase).toBe('streaming');
    await stop();
    await sending;
    expect(calls('ai_send')).toEqual([]);
    expect(calls('ai_cancel')).toEqual([]);
    expect(get(exchange)?.phase).toBe('cancelled');
  });

  it('Stop before the engine registered the stream asks again until it is cancelled', async () => {
    let registered = false;
    let finish: (() => void) | null = null;
    await reviewed({
      ai_send: () => new Promise<null>((resolve) => (finish = () => resolve(null))),
      ai_cancel: () => registered,
    });
    void send();
    await vi.waitFor(() => expect(calls('ai_send')).toHaveLength(1));
    const stream = streamOf();
    const stopping = stop();
    await vi.waitFor(() => expect(calls('ai_cancel').length).toBeGreaterThan(0));
    registered = true;
    await stopping;
    expect((calls('ai_cancel') as Json[]).at(-1)).toEqual({ streamId: stream });
    expect(calls('ai_cancel').length).toBeGreaterThan(1);
    await emitEvent(`ai://${stream}`, { type: 'cancelled', text: '' });
    finish!();
    expect(get(exchange)?.phase).toBe('cancelled');
  });
});
