// Review before send. Review and Send prepares once with the active request, its snapshot, the ticked
// Include response body, the question and the UI locale, and sends nothing. The preview opens as "What will
// be sent to Claude" with the masked context, the caption carrying the masked count, a closed "Request
// details" disclosure (endpoint, model, headers in order with the key as `***` and routing headers as they
// are) and the request JSON behind a toggle. Cancel closes the preview without sending. An empty question
// keeps Review disabled.
//
// | Clause  | Tests |
// | AC-24.a | ac24_a_* |
// | AC-24.b | ac24_b_* |
// | AC-24.c | ac24_c_* |
// | AC-24.d | ac24_d_* |
// | AC-24.e | ac24_e_* |
// | AC-24.f | ac24_f_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  BODY_TEXT,
  CONTEXT_TEXT,
  GATEWAY_BASE,
  GATEWAY_HEADERS,
  POST_JSON,
  QUESTION,
  SNAPSHOT,
  SONNET,
  all,
  anthropicPreview,
  arg,
  callCount,
  closeAll,
  controlOf,
  find,
  gatewayAi,
  gatewayPreview,
  isDisabled,
  lastCall,
  one,
  openMain,
  openPanel,
  review,
  settle,
  shown,
  summaryOf,
  text,
  tr,
  typeInto,
} from './helpers';

afterEach(closeAll);

/** Opens the Request details disclosure of the preview. */
async function openDetails(): Promise<HTMLElement> {
  const details = await find('assistant-preview-details');
  const summary = details.querySelector('summary');
  if (!summary) throw new Error('assistant-preview-details has no <summary>');
  await fireEvent.click(summary);
  if (details instanceof HTMLDetailsElement && !details.open) {
    details.open = true;
    details.dispatchEvent(new Event('toggle'));
  }
  await settle();
  return details;
}

const isOpen = (el: HTMLElement): boolean => (el instanceof HTMLDetailsElement ? el.open : el.getAttribute('aria-expanded') === 'true' || el.hasAttribute('open'));

describe('AC-24.a prepare', () => {
  it('ac24_a_review_prepares_once_with_the_ask_and_sends_nothing', async () => {
    await openMain();
    await openPanel();
    await review(QUESTION, true);
    await settle(60);
    expect(callCount('ai_prepare')).toBe(1);
    expect(arg(lastCall('ai_prepare'), 'ask')).toEqual({
      request_id: POST_JSON,
      snapshot_id: SNAPSHOT,
      include_body: true,
      include_error: false,
      question: QUESTION,
      locale: 'en',
      conversation_id: null,
      agent: false,
    });
    expect(callCount('ai_send')).toBe(0);
  });

  it('ac24_a_include_response_body_starts_unticked', async () => {
    await openMain();
    await openPanel();
    await review(QUESTION, false);
    expect(arg(lastCall('ai_prepare'), 'ask').include_body).toBe(false);
  });
});

describe('AC-24.b preview', () => {
  it('ac24_b_preview_summary_context_and_caption', async () => {
    await openMain();
    await openPanel();
    await review();
    const preview = await find('assistant-preview');
    expect(isOpen(preview)).toBe(true);
    expect(summaryOf(preview)).toBe(tr('en', 'assistant-preview-before', { provider: tr('en', 'assistant-name-anthropic') }));
    expect(summaryOf(preview)).toBe('What will be sent to Claude');
    expect((await find('assistant-preview-context')).textContent).toBe(CONTEXT_TEXT);
    const caption = await find('assistant-preview-caption');
    expect(text(caption)).toBe('Secrets and auth were masked. Nothing is sent until you press Send.');
    expect(caption.dataset.count).toBe('2');
  });
});

describe('AC-24.c request JSON', () => {
  it('ac24_c_json_toggle_shows_body_text', async () => {
    await openMain();
    await openPanel();
    await review();
    expect(one('assistant-preview-json') && shown(one('assistant-preview-json'))).toBeFalsy();
    await fireEvent.click(await find('assistant-preview-json-toggle'));
    const json = await find('assistant-preview-json');
    expect(json.textContent).toBe(BODY_TEXT);
  });
});

describe('AC-24.d cancel', () => {
  it('ac24_d_cancel_closes_the_preview_without_sending', async () => {
    await openMain();
    await openPanel();
    await review();
    await fireEvent.click(await find('assistant-cancel'));
    await waitFor(() => expect(one('assistant-preview')).toBeNull());
    await settle(60);
    expect(callCount('ai_send')).toBe(0);
  });
});

describe('AC-24.e empty question', () => {
  it('ac24_e_review_disabled_until_a_question', async () => {
    await openMain();
    await openPanel();
    const review = await find('assistant-review');
    expect(isDisabled(review)).toBe(true);
    const q = controlOf(await find('assistant-question'), 'input, textarea');
    await typeInto(q, 'x');
    await waitFor(() => expect(isDisabled(review)).toBe(false));
    await typeInto(q, '');
    await waitFor(() => expect(isDisabled(review)).toBe(true));
    await fireEvent.click(review);
    await settle(60);
    expect(callCount('ai_prepare')).toBe(0);
  });
});

describe('AC-24.f request details', () => {
  it('ac24_f_details_closed_then_endpoint_model_and_headers', async () => {
    await openMain();
    await openPanel();
    await review();
    const details = await find('assistant-preview-details');
    expect(isOpen(details)).toBe(false);
    expect(summaryOf(details)).toBe(tr('en', 'assistant-preview-details'));
    expect(summaryOf(details)).toBe('Request details');
    await openDetails();
    expect(text(await find('assistant-preview-endpoint'))).toBe(anthropicPreview().endpoint);
    expect(text(await find('assistant-preview-model'))).toBe(SONNET);
    const rows = all('assistant-preview-header', await find('assistant-preview-headers'));
    expect(rows.map(text)).toEqual(anthropicPreview().headers.map(([n, v]: [string, string]) => `${n}: ${v}`));
  });

  it('ac24_f_gateway_routing_header_shows_its_value_and_the_key_is_masked', async () => {
    await openMain({ ai: gatewayAi(), preview: gatewayPreview() });
    await openPanel();
    await review();
    await openDetails();
    expect(text(await find('assistant-preview-endpoint'))).toBe(`${GATEWAY_BASE}/v1/messages`);
    const rows = all('assistant-preview-header', await find('assistant-preview-headers')).map(text);
    expect(rows).toEqual(GATEWAY_HEADERS.map(([n, v]) => `${n}: ${v}`));
    expect(rows).toContain('X-Tenant: team-a');
    expect(rows).toContain('authorization: ***');
  });
});
