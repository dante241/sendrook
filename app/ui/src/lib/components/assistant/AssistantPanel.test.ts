// The Assistant panel on its own over the IPC double: Send registers the `ai://<stream>` listener before it
// calls `ai_send`, the reply and its segments are text (markup in them never becomes elements), the
// result's warnings show translated, and unmounting the panel cancels the stream (before it was sent: nothing
// is sent) while the store keeps the text received so far.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { userSettings } from '../../../../tests/acceptance/harness';
import { calls, emitEvent, listenerTargets, mockCommands } from '../../../test/ipc-mock';
import { setLang } from '../../i18n';
import { exchange, resetAssistant } from '../../stores/assistant';
import { settings } from '../../stores/settings';
import AssistantPanel from './AssistantPanel.svelte';

type Json = Record<string, any>;

const PREVIEW = {
  preview_id: 'pv-1',
  provider: 'ollama',
  model: 'llama3.2',
  endpoint: 'http://127.0.0.1:11434/api/chat',
  headers: [['content-type', 'application/json']],
  context_text: 'GET http://127.0.0.1:8080/uuid',
  body_text: '{}',
  masked_count: 0,
  bytes: 2,
};

/** The listeners `ai://<stream>` had when `ai_send` was called, by stream id. */
let heardAtSend: Record<string, number> = {};
let finishSend: (() => void) | null = null;

const one = (testid: string) => document.querySelector<HTMLElement>(`[data-testid="${testid}"]`);

async function mount(): Promise<string> {
  render(AssistantPanel, { props: { subject: () => ({ requestId: 'r-1', snapshotId: 's-1' }) } });
  const field = await waitFor(() => one('assistant-question') as HTMLTextAreaElement);
  await fireEvent.input(field, { target: { value: 'Why?' } });
  await fireEvent.click(one('assistant-review')!);
  await fireEvent.click(await waitFor(() => one('assistant-send')!));
  return waitFor(() => {
    const sent = calls('ai_send') as Json[];
    if (sent.length === 0) throw new Error('ai_send not called');
    return sent[0].streamId as string;
  });
}

beforeEach(async () => {
  heardAtSend = {};
  finishSend = null;
  resetAssistant();
  settings.reset();
  mockCommands({
    settings_get: () => ({ settings: userSettings({ ai: { provider: 'ollama', ollama: { models: ['llama3.2'] } } }), revision: 0 }),
    ai_prepare: () => PREVIEW,
    ai_send: (a: Json) => {
      heardAtSend[a.streamId] = listenerTargets(`ai://${a.streamId}`).length;
      return new Promise<null>((resolve) => (finishSend = () => resolve(null)));
    },
    ai_cancel: () => true,
  });
  await settings.load(null);
});

afterEach(() => {
  cleanup();
  resetAssistant();
});

describe('AssistantPanel', () => {
  it('listens to the stream before sending, with the preview and stream ids', async () => {
    const stream = await mount();
    expect(heardAtSend[stream]).toBe(1);
    expect(calls('ai_send')).toEqual([{ previewId: 'pv-1', streamId: stream }]);
    expect((calls('ai_prepare') as Json[])[0].ask).toMatchObject({ request_id: 'r-1', snapshot_id: 's-1', include_error: false, question: 'Why?' });
  });

  it('shows streamed and finished reply text as text, code in a block, never as markup', async () => {
    const stream = await mount();
    const markup = '<img src=x onerror="window.__pwned = 1"><b>bold</b>';
    await emitEvent(`ai://${stream}`, { type: 'delta', text: markup });
    await waitFor(() => expect(one('assistant-bubble-reply')!.textContent).toContain(markup));
    expect(one('assistant-panel')!.querySelector('img, b:not(.panel-name)')).toBeNull();

    const result = { text: markup, segments: [{ type: 'text', text: markup }, { type: 'code', lang: 'html', text: '<script>1</script>' }], warnings: [] };
    await emitEvent(`ai://${stream}`, { type: 'done', result });
    finishSend?.();
    const reply = await waitFor(() => {
      const pre = one('assistant-bubble-reply')!.querySelector('pre');
      if (!pre) throw new Error('no code block');
      return one('assistant-bubble-reply')!;
    });
    expect(reply.querySelector('pre')!.textContent).toBe('<script>1</script>');
    expect(reply.querySelector('img, script')).toBeNull();
    expect((window as unknown as Json).__pwned).toBeUndefined();
    await waitFor(() => expect(one('assistant-review')).not.toBeNull());
  });

  it('shows the reply_truncated warning of the result, translated', async () => {
    setLang('en');
    const stream = await mount();
    const warnings = [{ code: 'ai.reply_truncated', message: 'reply truncated' }];
    await emitEvent(`ai://${stream}`, { type: 'done', result: { text: 'Hel', segments: [{ type: 'text', text: 'Hel' }], warnings } });
    const warning = await waitFor(() => one('assistant-warning')!);
    expect(warning.dataset.code).toBe('ai.reply_truncated');
    expect(warning.textContent).toBe('The reply was cut at the size limit.');
    setLang('vi');
    await waitFor(() => expect(one('assistant-warning')!.textContent).toBe('Câu trả lời bị cắt ở giới hạn kích thước.'));
    setLang('en');
  });

  it('unmounting right after Send, before the stream is listened to, sends nothing', async () => {
    render(AssistantPanel, { props: { subject: () => null } });
    const field = await waitFor(() => one('assistant-question') as HTMLTextAreaElement);
    await fireEvent.input(field, { target: { value: 'Why?' } });
    await fireEvent.click(one('assistant-review')!);
    const sendButton = await waitFor(() => one('assistant-send')!);
    sendButton.click();
    cleanup();
    await waitFor(() => expect(get(exchange)?.phase).toBe('cancelled'));
    expect(calls('ai_send')).toEqual([]);
  });

  it('unmounting mid-stream cancels it and keeps the text received so far', async () => {
    const stream = await mount();
    await emitEvent(`ai://${stream}`, { type: 'delta', text: 'Hel' });
    await waitFor(() => expect(get(exchange)?.reply).toBe('Hel'));
    cleanup();
    await waitFor(() => expect(calls('ai_cancel')).toEqual([{ streamId: stream }]));
    await emitEvent(`ai://${stream}`, { type: 'cancelled', text: '' });
    finishSend?.();
    await waitFor(() => expect(get(exchange)?.phase).toBe('cancelled'));
    expect(get(exchange)?.reply).toBe('Hel');
  });
});
