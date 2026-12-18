// The agent pieces of the panel on their own: a step row speaks the app's language (a synthetic result
// with no `args` reads its plain fields), shows Details only once the result is in, and the Continue card
// runs Continue or Stop and nothing else.

import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { createRawSnippet } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { AiPreview } from '../../bindings';
import { setLang } from '../../i18n';
import type { AgentStep as Step } from '../../stores/assistant';
import AgentReview from './AgentReview.svelte';
import AgentStep from './AgentStep.svelte';

afterEach(() => {
  cleanup();
  setLang('en');
});

const step = (patch: Partial<Step>): Step => ({
  callId: 'c1',
  tool: 'list_collections',
  args: '{"workspace":"/Users/me/Shop"}',
  state: 'ok',
  code: null,
  status: null,
  detail: '{"nodes":[]}',
  ...patch,
});

const row = () => document.querySelector<HTMLElement>('[data-testid="assistant-agent-step"]')!;
const summary = () => row().querySelector('.summary')!.textContent;

describe('AgentStep', () => {
  it('speaks Vietnamese, including the sentence of a synthetic result read from its plain fields', () => {
    setLang('vi');
    const ok = step({});
    render(AgentStep, { step: ok, steps: [ok] });
    expect(summary()).toBe('Đã liệt kê request trong Shop');
    cleanup();
    const limit = step({ state: 'failed', code: 'ai.tool_calls_limit', detail: '{"code":"ai.tool_calls_limit","max":4}' });
    render(AgentStep, { step: limit, steps: [limit] });
    expect(row().dataset).toMatchObject({ state: 'failed', code: 'ai.tool_calls_limit' });
    expect(summary()).toBe('Model gọi hơn 4 công cụ một lúc; phần còn lại bị bỏ qua.');
  });

  it('a running step has no Details and an empty code', () => {
    const running = step({ state: 'running', detail: null });
    render(AgentStep, { step: running, steps: [running] });
    expect(row().dataset.code).toBe('');
    expect(row().querySelector('details')).toBeNull();
    expect(row().querySelector('[data-testid="assistant-agent-step-detail"]')).toBeNull();
  });
});

describe('AgentReview', () => {
  const preview = { preview_id: 'pv-2', provider: 'anthropic', appended_text: 'list_collections: {}' } as AiPreview;
  const details = createRawSnippet(() => ({ render: () => '<span data-testid="details"></span>' }));

  it('Continue and Stop each run their own action once', async () => {
    const oncontinue = vi.fn();
    const onstop = vi.fn();
    render(AgentReview, { preview, provider: 'Claude', details, oncontinue, onstop });
    const card = document.querySelector<HTMLElement>('[data-testid="assistant-agent-review"]')!;
    expect(card.textContent).toContain('Send tool results to Claude');
    expect(card.querySelector('[data-testid="details"]')).not.toBeNull();
    await fireEvent.click(card.querySelector('[data-testid="assistant-agent-continue"]')!);
    expect([oncontinue.mock.calls.length, onstop.mock.calls.length]).toEqual([1, 0]);
    await fireEvent.click(card.querySelector('[data-testid="assistant-stop"]')!);
    expect([oncontinue.mock.calls.length, onstop.mock.calls.length]).toEqual([1, 1]);
  });
});
