// Models, Test Connection and the idle timeout in Settings › Assistant (gateway). The model list is edited
// in place: add, remove, move up; the first row is labelled Default and every change writes
// `ai.gateway.models`. Fetch from Provider calls `ai_models` and offers the discovered names as one-click
// suggestions; a `ai.models_unavailable` warning shows its sentence and the list stays editable. Test
// Connection shows "Connected (<model>)" or the sentence of the error code. The idle timeout shows 60 and
// writes `ai.stream_idle_timeout_sec`; a refused value shows its sentence in place. Nothing calls
// `ai_models` or `ai_test_connection` until its button is pressed.
//
// | Clause  | Tests |
// | AC-35.a | ac35_a_* |
// | AC-35.b | ac35_b_* |
// | AC-35.c | ac35_c_* |
// | AC-35.d | ac35_d_* |
// | AC-35.e | ac35_e_* |
// | AC-35.f | ac35_f_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  GATEWAY_BASE,
  HAIKU,
  SONNET,
  ai,
  all,
  arg,
  callCount,
  callsOf,
  chooseText,
  closeAll,
  codeText,
  controlOf,
  enter,
  errorInfo,
  find,
  gatewayAi,
  ipcLog,
  isDisabled,
  lastCall,
  one,
  openAssistantSettings,
  settle,
  text,
  tr,
  writtenAi,
} from './helpers';

afterEach(closeAll);

const EMPTY_MODELS = () => gatewayAi({ gateway: { base_url: GATEWAY_BASE, auth_scheme: 'bearer', custom_headers: { 'X-Tenant': 'team-a' } } });
const modelRows = (): HTMLElement[] => all('settings-assistant-model', one('settings-assistant-models') ?? document);
const rowNames = (): string[] =>
  modelRows().map((r) => {
    const input = r.querySelector('input');
    return input ? input.value : text(r).replace(tr('en', 'settings-assistant-models-default'), '').trim();
  });

async function addModel(name: string): Promise<void> {
  const before = modelRows().length;
  await enter(await find('settings-assistant-model-input'), name);
  if (modelRows().length === before) await fireEvent.click(await find('settings-assistant-model-add'));
  await waitFor(() => expect(rowNames()).toContain(name));
}

function rowOf(name: string): HTMLElement {
  const i = rowNames().indexOf(name);
  if (i < 0) throw new Error(`no model row ${name} in ${JSON.stringify(rowNames())}`);
  return modelRows()[i];
}

describe('AC-35.a model list', () => {
  it('ac35_a_add_two_move_the_second_up_writes_the_order', async () => {
    await openAssistantSettings(EMPTY_MODELS());
    await find('settings-assistant-models');
    await addModel('m-1');
    await waitFor(() => expect(writtenAi().gateway.models).toEqual(['m-1']));
    await addModel('m-2');
    await waitFor(() => expect(writtenAi().gateway.models).toEqual(['m-1', 'm-2']));
    await fireEvent.click(await find('settings-assistant-model-up', rowOf('m-2')));
    await waitFor(() => expect(writtenAi().gateway.models).toEqual(['m-2', 'm-1']));
    await waitFor(() => expect(rowNames()).toEqual(['m-2', 'm-1']));
    const def = all('settings-assistant-models-default');
    expect(def).toHaveLength(1);
    expect(modelRows()[0].contains(def[0])).toBe(true);
    expect(text(def[0])).toBe(tr('en', 'settings-assistant-models-default'));
  });

  it('ac35_a_remove_writes_the_rest', async () => {
    await openAssistantSettings(gatewayAi());
    await waitFor(() => expect(rowNames()).toEqual([SONNET, HAIKU]));
    await fireEvent.click(await find('settings-assistant-model-remove', rowOf(SONNET)));
    await waitFor(() => expect(writtenAi().gateway.models).toEqual([HAIKU]));
    await waitFor(() => expect(modelRows()[0].contains(one('settings-assistant-models-default'))).toBe(true));
  });
});

describe('AC-35.b fetch from provider', () => {
  it('ac35_b_refresh_calls_ai_models_and_a_suggestion_adds_in_one_click', async () => {
    await openAssistantSettings(gatewayAi(), { models: { discovered: ['m-a'], configured: [SONNET, HAIKU], warnings: [] } });
    const refresh = await find('settings-assistant-models-refresh');
    expect(text(refresh)).toBe(tr('en', 'settings-assistant-models-refresh'));
    await fireEvent.click(refresh);
    await waitFor(() => expect(callCount('ai_models')).toBe(1));
    expect(arg(lastCall('ai_models'), 'provider')).toBe('gateway');
    const suggestion = await waitFor(() => {
      const s = all('settings-assistant-models-suggestion').find((e) => text(e).includes('m-a'));
      if (!s) throw new Error('no m-a suggestion');
      return s;
    });
    await fireEvent.click(suggestion);
    await waitFor(() => expect(writtenAi().gateway.models).toContain('m-a'));
    expect(writtenAi().gateway.models).toEqual(expect.arrayContaining([SONNET, HAIKU, 'm-a']));
  });
});

describe('AC-35.c models warning', () => {
  it('ac35_c_warning_shows_its_sentence_and_the_list_stays_editable', async () => {
    const warning = { code: 'ai.models_unavailable', args: { provider: 'gateway', cause: 'ai.unreachable' }, message: 'Could not list models' };
    await openAssistantSettings(gatewayAi(), { models: { discovered: [], configured: [SONNET, HAIKU], warnings: [warning] } });
    await fireEvent.click(await find('settings-assistant-models-refresh'));
    const shown = await find('settings-assistant-models-warning');
    expect(text(shown)).toBe(codeText('en', 'ai.models_unavailable', warning.args));
    expect(isDisabled(await find('settings-assistant-model-input'))).toBe(false);
    await addModel('m-typed');
    await waitFor(() => expect(writtenAi().gateway.models).toEqual([SONNET, HAIKU, 'm-typed']));
  });
});

describe('AC-35.d test connection', () => {
  it('ac35_d_ok_shows_connected_with_the_model', async () => {
    await openAssistantSettings(gatewayAi(), { connection: { model: 'm-1', status: 200 } });
    const test = await find('settings-assistant-test');
    expect(text(test)).toBe(tr('en', 'settings-assistant-test'));
    await fireEvent.click(test);
    await waitFor(() => expect(callCount('ai_test_connection')).toBe(1));
    expect(arg(lastCall('ai_test_connection'), 'provider')).toBe('gateway');
    await waitFor(() => expect(text(one('settings-assistant-test-result'))).toBe('Connected (m-1)'));
    expect(tr('en', 'settings-assistant-test-ok', { model: 'm-1' })).toBe('Connected (m-1)');
  });

  it('ac35_d_error_shows_the_sentence_of_its_code', async () => {
    await openAssistantSettings(gatewayAi(), { connection: errorInfo('ai.key_invalid') });
    await fireEvent.click(await find('settings-assistant-test'));
    await waitFor(() => expect(text(one('settings-assistant-test-result'))).toBe(codeText('en', 'ai.key_invalid')));
  });
});

describe('AC-35.e idle timeout', () => {
  it('ac35_e_shows_60_and_writes_90', async () => {
    await openAssistantSettings(gatewayAi());
    const idle = controlOf<HTMLInputElement>(await find('settings-assistant-idle'), 'input');
    expect(idle.value).toBe('60');
    await enter(idle, '90');
    await waitFor(() => expect(writtenAi().stream_idle_timeout_sec).toBe(90));
  });

  it('ac35_e_default_60_when_settings_omit_it', async () => {
    const s = gatewayAi();
    delete s.stream_idle_timeout_sec;
    await openAssistantSettings(s);
    expect(controlOf<HTMLInputElement>(await find('settings-assistant-idle'), 'input').value).toBe('60');
  });

  it('ac35_e_zero_is_refused_in_place_and_nothing_changes', async () => {
    await openAssistantSettings(gatewayAi());
    await enter(await find('settings-assistant-idle'), '0');
    const err = await find('settings-assistant-idle-error');
    expect(text(err)).toBe(codeText('en', 'ai.timeout_invalid', { secs: '0' }));
    expect(ai.settings.ai.stream_idle_timeout_sec).toBe(60);
  });
});

describe('AC-35.f no calls before a button', () => {
  it('ac35_f_editing_never_lists_models_or_tests_the_connection', async () => {
    const popup = await openAssistantSettings(null);
    await chooseText(popup, tr('en', 'settings-assistant-kind-gateway'));
    await enter(await find('settings-assistant-base'), GATEWAY_BASE);
    await addModel('m-1');
    await fireEvent.click(await find('settings-assistant-header-add'));
    const row = await waitFor(() => {
      const r = all('settings-assistant-header').at(-1);
      if (!r) throw new Error('no header row');
      return r;
    });
    await enter(await find('settings-assistant-header-name', row), 'X-Tenant');
    await enter(await find('settings-assistant-header-value', row), 't1');
    await chooseText(popup, tr('en', 'settings-assistant-kind-anthropic'));
    await settle(100);
    expect(ipcLog.filter((c) => c === 'ai_models' || c === 'ai_test_connection')).toEqual([]);
    expect(callsOf('ai_models')).toEqual([]);
    expect(callsOf('ai_test_connection')).toEqual([]);
  });
});
