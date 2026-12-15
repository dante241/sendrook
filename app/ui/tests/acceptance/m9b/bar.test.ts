// The mock bar of the open spec over the fixture GUI: shown in Editor and Docs, the switch (create then
// start, start, stop), URL, source caption, a refused start, and the latency / error rate fields with
// their 300 ms debounce and validation.
//
// | Clause  | Tests |
// | AC-28.a | ac28_a_* |
// | AC-28.b | ac28_b_* |
// | AC-28.c | ac28_c_* |
// | AC-28.d | ac28_d_* |
// | AC-28.e | ac28_e_* |
// | AC-28.f | ac28_f_* |
// | AC-29.a | ac29_a_* |
// | AC-29.b | ac29_b_* |
// | AC-29.c | ac29_c_* |
// | AC-29.d | ac29_d_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { tCode } from '../../../src/lib/i18n';
import { typeInto } from '../harness';
import { order, segment } from '../m9a/helpers';
import { USERS, calls, closeApiDesign, errorInfo, find, helpOf, input, isOn, mockInfo, nameOf, one, openMockDesign, savedMocks, settle, text, tr, waitGone } from './helpers';

afterEach(closeApiDesign);

const PETS_SEARCH = '&spec=specs%2Fpetstore.yaml';

const toggle = () => find('mock-toggle');

describe('AC-28 mock bar', () => {
  it('ac28_a_the_bar_shows_in_editor_and_docs_with_a_spec_and_not_without', async () => {
    await openMockDesign();
    await find('mock-bar');
    await fireEvent.click(segment('apidesign-view', 'apidesign-view-docs'));
    await find('spec-docs');
    expect(one('mock-bar')).not.toBeNull();
    await closeApiDesign();

    await openMockDesign({ handlers: { spec_list: () => [] } });
    await settle(100);
    expect(one('mock-bar')).toBeNull();
  });

  it('ac28_b_the_toggle_is_a_switch_named_after_the_spec_and_on_while_the_mock_runs', async () => {
    await openMockDesign();
    const el = await toggle();
    expect(el.getAttribute('role')).toBe('switch');
    expect(nameOf(el)).toBe(tr('en', 'apidesign-mock-toggle', { name: 'users.openapi.yaml' }));
    expect(nameOf(el)).toBe('Mock server for users.openapi.yaml');
    await waitFor(() => expect(isOn(el)).toBe(true));
  });

  it('ac28_c_on_without_a_mock_creates_then_starts_it', async () => {
    await openMockDesign({ handlers: { mock_server_list: () => [savedMocks()[1]], mock_list: () => [] } });
    const el = await toggle();
    await waitFor(() => expect(isOn(el)).toBe(false));
    order.length = 0;
    await fireEvent.click(el);
    await waitFor(() => expect(calls('mock_start')).toEqual([{ id: 'm-new' }]));
    expect(calls('mock_server_create')).toEqual([{ path: USERS }]);
    const steps = order.filter((c) => c === 'mock_server_create' || c === 'mock_start');
    expect(steps).toEqual(['mock_server_create', 'mock_start']);
  });

  it('ac28_c_on_with_a_saved_mock_only_starts_it', async () => {
    await openMockDesign({ search: PETS_SEARCH });
    const el = await toggle();
    await waitFor(() => expect(isOn(el)).toBe(false));
    await fireEvent.click(el);
    await waitFor(() => expect(calls('mock_start')).toEqual([{ id: 'm-pets' }]));
    expect(calls('mock_server_create')).toEqual([]);
  });

  it('ac28_c_off_stops_the_mock', async () => {
    await openMockDesign();
    const el = await toggle();
    await waitFor(() => expect(isOn(el)).toBe(true));
    await fireEvent.click(el);
    await waitFor(() => expect(calls('mock_stop')).toEqual([{ id: 'm-users' }]));
  });

  it('ac28_d_the_url_is_the_running_url_or_the_saved_port', async () => {
    await openMockDesign();
    await waitFor(async () => expect(text(await find('mock-url'))).toBe('http://127.0.0.1:4010'));
    await closeApiDesign();

    await openMockDesign({ search: PETS_SEARCH });
    await waitFor(async () => expect(text(await find('mock-url'))).toBe('http://127.0.0.1:4011'));
  });

  it('ac28_e_the_source_caption_counts_saved_examples_and_has_a_title', async () => {
    await openMockDesign();
    const src = await find('mock-source');
    await waitFor(() => expect(text(src)).toBe('from spec + 6 saved examples'));
    expect(text(src)).toBe(tr('en', 'apidesign-mock-source', { examples: 6 }));
    expect(src.getAttribute('title')).toBe('from spec + 6 saved examples');
    await closeApiDesign();

    await openMockDesign({ handlers: { mock_list: () => [mockInfo({ examples: 0 })] } });
    const none = await find('mock-source');
    await waitFor(() => expect(text(none)).toBe('from spec'));
    expect(none.getAttribute('title')).toBe('from spec');
  });

  it('ac28_f_a_refused_start_shows_the_coded_error_and_a_later_start_clears_it', async () => {
    let refuse = true;
    const refused = errorInfo('mock.port_in_use', { port: '4011' });
    await openMockDesign({
      search: PETS_SEARCH,
      handlers: {
        mock_start: ({ id }) => {
          if (refuse) throw refused;
          return mockInfo({ id, name: 'Petstore mock', port: 4011, url: 'http://127.0.0.1:4011' });
        },
      },
    });
    const el = await toggle();
    await fireEvent.click(el);
    const error = await find('mock-bar-error');
    expect(error.dataset.code).toBe('mock.port_in_use');
    expect(text(error)).toBe(tCode('mock.port_in_use', { port: '4011' }));
    expect(isOn(el)).toBe(false);

    refuse = false;
    await fireEvent.click(await toggle());
    await waitFor(() => expect(calls('mock_start')).toHaveLength(2));
    await waitGone('mock-bar-error');
  });
});

describe('AC-29 latency and error rate', () => {
  it('ac29_a_fields_start_at_the_saved_knobs_and_are_named_latency_and_error_rate', async () => {
    await openMockDesign();
    await find('mock-latency');
    await waitFor(() => expect(input('mock-latency').value).toBe('120'));
    expect(input('mock-error-rate').value).toBe('5');
    expect(nameOf(input('mock-latency'))).toBe('Latency');
    expect(nameOf(input('mock-error-rate'))).toBe('Error rate');
    expect(nameOf(input('mock-latency'))).toBe(tr('en', 'apidesign-mock-latency'));
    expect(nameOf(input('mock-error-rate'))).toBe(tr('en', 'apidesign-mock-error-rate'));
  });

  it('ac29_b_one_mock_update_300_ms_after_the_last_edit', async () => {
    await openMockDesign();
    await find('mock-latency');
    await typeInto(input('mock-latency'), '250');
    await settle(100);
    expect(calls('mock_update'), 'not before 300 ms').toEqual([]);
    await waitFor(() => expect(calls('mock_update')).toHaveLength(1), { timeout: 1000 });
    expect(calls('mock_update')).toEqual([{ id: 'm-users', knobs: { latency_ms: 250, error_rate: 5 } }]);

    await typeInto(input('mock-latency'), '3');
    await typeInto(input('mock-latency'), '30');
    await typeInto(input('mock-latency'), '300');
    await settle(600);
    expect(calls('mock_update').slice(1)).toEqual([{ id: 'm-users', knobs: { latency_ms: 300, error_rate: 5 } }]);
  });

  it('ac29_c_a_decimal_error_rate_and_a_stopped_mock_both_update', async () => {
    await openMockDesign({ search: PETS_SEARCH });
    await find('mock-error-rate');
    await typeInto(input('mock-error-rate'), '5.5');
    await waitFor(() => expect(calls('mock_update')).toHaveLength(1), { timeout: 1000 });
    expect(calls('mock_update')).toEqual([{ id: 'm-pets', knobs: { latency_ms: 0, error_rate: 5.5 } }]);
  });

  it('ac29_d_out_of_range_or_non_numbers_mark_the_field_invalid_without_ipc', async () => {
    await openMockDesign();
    await find('mock-latency');
    const cases: Array<[string, string, string]> = [
      ['mock-latency', '-1', 'apidesign-mock-invalid-latency'],
      ['mock-latency', '60001', 'apidesign-mock-invalid-latency'],
      ['mock-latency', 'abc', 'apidesign-mock-invalid-latency'],
      ['mock-latency', '', 'apidesign-mock-invalid-latency'],
      ['mock-error-rate', '101', 'apidesign-mock-invalid-error-rate'],
    ];
    for (const [id, value, help] of cases) {
      await typeInto(input(id), value);
      await waitFor(() => expect(input(id).getAttribute('aria-invalid'), `${id} ${JSON.stringify(value)}`).toBe('true'));
      expect(helpOf(input(id)), `${id} ${JSON.stringify(value)}`).toBe(tr('en', help));
    }
    await settle(500);
    expect(calls('mock_update')).toEqual([]);
  });
});
