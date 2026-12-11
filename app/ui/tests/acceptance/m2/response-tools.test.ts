// Response filters (JSONPath / jq) and comparison with the previous response or a
// saved example, as the viewer drives them through the transform commands.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import {
  ID,
  arg,
  bootWorkspace,
  calls,
  byTestId,
  callCount,
  diffRow,
  errorInfo,
  exampleSummary,
  lastCall,
  one,
  responseView,
  reveal,
  showResponse,
  typeInto,
  type Json,
  type World,
} from '../harness';
import { find, gone, settle, trCode } from './helpers';

const CURRENT = '01HXACCEPTS0000000000000S2';
const PREVIOUS = '01HXACCEPTS0000000000000S1';

async function withResponse(patch: Partial<World> = {}, view: Json = {}) {
  const booted = await bootWorkspace(patch);
  await showResponse(ID.list, responseView({ snapshot_id: CURRENT, previous_snapshot_id: PREVIOUS, ...view }));
  return booted;
}

async function filterInput(): Promise<HTMLInputElement> {
  return (await reveal('resp-filter-input')) as HTMLInputElement;
}

async function applyWithEnter(expression: string) {
  const input = await filterInput();
  await typeInto(input, expression);
  await fireEvent.keyDown(input, { key: 'Enter' });
}

/** The compare choice, shown by the compare action of the body's sub-bar. */
async function compareSelect(): Promise<HTMLSelectElement> {
  if (!one('resp-compare-with')) await fireEvent.click(await reveal('resp-compare'));
  return (await find('resp-compare-with')) as HTMLSelectElement;
}

/** Picks `value` as a user would: a select fires no change for the option it already shows (opening the
 * comparison picks the previous response by default). */
async function compareWith(value: string) {
  const select = await compareSelect();
  if (select.value === value) return;
  await fireEvent.change(select, { target: { value } });
}

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

describe('filtering a response', () => {
  it('typing sends nothing; Enter runs one filter on the current snapshot in the language the expression starts with', async () => {
    await withResponse();
    const input = await filterInput();
    for (const text of ['$', '$.', '$.id']) await fireEvent.input(input, { target: { value: text } });
    await settle();
    expect(callCount('response_filter')).toBe(0);

    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(callCount('response_filter')).toBe(1));
    const first = lastCall('response_filter');
    expect(first.source).toEqual({ type: 'snapshot', id: CURRENT });
    expect(first.spec).toEqual({ language: 'json_path', expression: '$.id' });

    await typeInto(input, '.id');
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(callCount('response_filter')).toBe(2));
    expect(lastCall('response_filter').spec).toEqual({ language: 'jq', expression: '.id' });
  });

  it('shows the result page beside the original body and clearing closes the document', async () => {
    await withResponse({ filterText: '"filtered-value"' });
    await applyWithEnter('$.name');
    const result = await find('resp-filter-result');
    await waitFor(() => expect(result.textContent).toContain('filtered-value'));
    const doc = lastCall('response_filter_text').document;
    expect(doc).toBe(lastCall('response_filter').job);
    expect(one('response-body')).not.toBeNull();

    await fireEvent.click(one('resp-filter-input-clear')!);
    await gone('resp-filter-result');
    expect(one('response-body')).not.toBeNull();
    await waitFor(() => expect(lastCall('response_document_close')?.document).toBe(doc));
  });

  it('an invalid filter shows the translated error and keeps the body', async () => {
    const detail = { language: 'json_path', reason: 'unexpected end' };
    await withResponse({
      handlers: {
        response_filter: () => {
          throw errorInfo('response.invalid_filter', detail);
        },
      },
    });
    await applyWithEnter('$.items[');
    const error = await find('resp-filter-error');
    expect(error.textContent).toContain(trCode('en', 'response.invalid_filter', detail));
    expect(one('response-body')).not.toBeNull();
  });

  it('only the latest of two overlapping filters is shown and the older document is closed', async () => {
    const pending: Record<string, ReturnType<typeof deferred<Json>>> = {};
    const jobs: Record<string, string> = {};
    await withResponse({
      handlers: {
        response_filter: (a: Json) => {
          const d = deferred<Json>();
          pending[a.spec.expression] = d;
          return d.promise.then(() => ({ id: a.job, total_lines: 1, bytes: 3 }));
        },
        response_filter_text: (a: Json) => {
          const which = Object.entries(jobs).find(([, job]) => job === a.document)?.[0] ?? '?';
          return { start: 0, lines: [`result-${which}`], total_lines: 1 };
        },
      },
    });
    await applyWithEnter('$.a');
    await waitFor(() => expect(pending['$.a']).toBeDefined());
    jobs.A = lastCall('response_filter').job;
    await applyWithEnter('$.b');
    await waitFor(() => expect(pending['$.b']).toBeDefined());
    jobs.B = lastCall('response_filter').job;
    expect(jobs.A).not.toBe(jobs.B);

    pending['$.b'].resolve(null);
    const result = await find('resp-filter-result');
    await waitFor(() => expect(result.textContent).toContain('result-B'));
    pending['$.a'].resolve(null);
    await settle(50);
    expect(one('resp-filter-result')!.textContent).toContain('result-B');
    expect(one('resp-filter-result')!.textContent).not.toContain('result-A');
    await waitFor(() => expect((calls('response_document_close') as Json[]).map((c) => c.document)).toContain(jobs.A));
  });

  it('a running transform can be cancelled and a cancelled result is not an error', async () => {
    const d = deferred<Json>();
    await withResponse({ handlers: { response_filter: () => d.promise } });
    await applyWithEnter('.items[]');
    const cancel = await find('resp-transform-cancel');
    const job = lastCall('response_filter').job;
    await fireEvent.click(cancel);
    await waitFor(() => expect(lastCall('response_transform_cancel')?.job).toBe(job));
    d.resolve(null);
    await settle(50);
    expect(byTestId('error-card')).toHaveLength(0);
    expect(one('resp-filter-error')).toBeNull();
  });

  it('a 200,000-line result renders at most 200 lines', async () => {
    const lines = Array.from({ length: 200_000 }, (_, i) => `"v${i}"`);
    await withResponse({ filterText: lines.join('\n') });
    await applyWithEnter('$.items[*].id');
    const result = await find('resp-filter-result');
    await waitFor(() => expect(result.textContent).toContain('"v0"'));
    const rendered = new Set(result.textContent!.match(/"v\d+"/g) ?? []);
    expect(rendered.size).toBeGreaterThan(0);
    expect(rendered.size).toBeLessThanOrEqual(200);
  });
});

describe('comparing responses', () => {
  const rows = [diffRow('equal', 1, 1, 'a'), diffRow('delete', 2, null, 'b'), diffRow('insert', null, 2, 'B'), diffRow('equal', 3, 3, 'c')];

  it('comparing with the previous response renders typed rows with line numbers and +/- marks', async () => {
    await withResponse({ diffRows: rows });
    await compareWith('previous');
    await waitFor(() => expect(callCount('response_diff')).toBe(1));
    const call = lastCall('response_diff');
    expect(call.current).toEqual({ type: 'snapshot', id: CURRENT });
    expect(call.baseline).toEqual({ type: 'snapshot', id: PREVIOUS });
    await find('diff-view');
    const shown = await waitFor(() => {
      const r = byTestId('diff-row');
      if (r.length !== 4) throw new Error(`${r.length} rows`);
      return r;
    });
    expect(shown.map((r) => r.dataset.kind)).toEqual(['equal', 'delete', 'insert', 'equal']);
    expect(shown[1].dataset.oldLine).toBe('2');
    expect(shown[2].dataset.newLine).toBe('2');
    expect(shown[1].textContent).toContain('-');
    expect(shown[2].textContent).toContain('+');
  });

  it('without a previous response that choice is disabled, and saved examples are offered', async () => {
    const example = exampleSummary('01HXACCEPTE0000000000000E1', ID.list, 'Success');
    await withResponse({ examples: { [ID.list]: [example] } }, { previous_snapshot_id: null });
    const select = await compareSelect();
    await waitFor(() => expect(lastCall('example_list') && arg(lastCall('example_list'), 'request_id')).toBe(ID.list));
    const previous = Array.from(select.options).find((o) => o.value === 'previous')!;
    expect(previous.disabled).toBe(true);
    expect((previous.title || previous.textContent || '').trim()).not.toBe('');
    await waitFor(() => expect(Array.from(select.options).map((o) => o.value)).toContain(`example:${example.id}`));

    await compareWith(`example:${example.id}`);
    await waitFor(() => expect(lastCall('response_diff')?.baseline).toEqual({ type: 'example', id: example.id }));
  });

  it('the summary counts added and removed lines, and identical bodies show the empty state', async () => {
    await withResponse({ diffRows: rows });
    await compareWith('previous');
    const summary = await find('diff-summary');
    await waitFor(() => expect(summary.textContent).toMatch(/1\D+1|1.*1/));

    await withResponse({ diffRows: [diffRow('equal', 1, 1, 'a'), diffRow('equal', 2, 2, 'b')] });
    await compareWith('previous');
    await find('diff-empty');
  });
});
