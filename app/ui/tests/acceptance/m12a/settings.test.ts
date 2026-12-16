// Settings › Assistant. The section sits last in the sidebar (sparkles on a purple tile) and opens with the
// privacy sentence. The provider pop-up starts at Off and lists Gateway, Anthropic, OpenAI-compatible and
// Ollama; only the fields of the chosen kind show. Gateway: Base URL (required), API key, Auth scheme and a
// custom header table that refuses credential names in place. Anthropic: key and optional Base URL. OpenAI:
// Base URL and key. Ollama: Base URL with the local placeholder and no key. The key goes to the keychain
// through `secret_set` and never into settings; a saved key shows "Saved" and Remove. Without a workspace
// the key field is disabled with a hint. Searching "base url" keeps only the Assistant section.
//
// | Clause  | Tests |
// | AC-27.a | ac27_a_* |
// | AC-27.b | ac27_b_* |
// | AC-27.c | ac27_c_* |
// | AC-27.d | ac27_d_* |
// | AC-27.e | ac27_e_* |
// | AC-27.f | ac27_f_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  GATEWAY_BASE,
  all,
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
  isDisabled,
  lastCall,
  load,
  one,
  openAssistantSettings,
  optionTexts,
  selectOf,
  settingsWrites,
  settle,
  shown,
  text,
  tr,
  writtenAi,
  type Json,
} from './helpers';

afterEach(closeAll);

const FIELDS = ['settings-assistant-base', 'settings-assistant-key', 'settings-assistant-scheme', 'settings-assistant-headers'];
const visibleFields = (): string[] => FIELDS.filter((id) => shown(one(id)));
const kindBlock = (): HTMLElement | null => one('settings-assistant-kind');

describe('AC-27.a section', () => {
  it('ac27_a_assistant_section_is_last_with_sparkles_on_purple', async () => {
    await openAssistantSettings(null);
    const ids = Array.from(document.querySelectorAll('[data-testid^="settings-section-"]')).map((e) => e.getAttribute('data-testid'));
    expect(ids.at(-1)).toBe('settings-section-assistant');
    const row = await find('settings-section-assistant');
    expect(text(row)).toContain(tr('en', 'settings-section-assistant'));
    expect(row.querySelector('.tile.purple')).not.toBeNull();
    const screen = await load<Json>('lib/components/settings/SettingsScreen.svelte');
    const info = (screen.SECTIONS as Json[]).find((s) => s.id === 'assistant');
    expect(info?.icon).toBe('sparkles');
    expect(info?.color).toBe('purple');
    expect(screen.SECTION_IDS).toContain('assistant');
  });

  it('ac27_a_privacy_sentence', async () => {
    await openAssistantSettings(null);
    const privacy = await find('settings-assistant-privacy');
    expect(text(privacy)).toBe(tr('en', 'settings-assistant-privacy'));
    expect(text(privacy)).toBe('There is no Sendrook server. Your data goes straight to the provider, and only when you press Send.');
  });
});

describe('AC-27.b provider', () => {
  it('ac27_b_off_by_default_with_the_four_kinds', async () => {
    const popup = await openAssistantSettings(null);
    expect(text(selectOf(popup).selectedOptions[0])).toBe(tr('en', 'settings-assistant-kind-off'));
    expect(optionTexts(popup)).toEqual(['Off', 'Gateway', 'Anthropic', 'OpenAI-compatible', 'Ollama']);
    expect(visibleFields()).toEqual([]);
  });

  it('ac27_b_choosing_gateway_writes_the_provider_and_shows_its_fields', async () => {
    const popup = await openAssistantSettings(null);
    await chooseText(popup, tr('en', 'settings-assistant-kind-gateway'));
    await waitFor(() => expect(callCount('settings_set')).toBeGreaterThan(0));
    expect(writtenAi().provider).toBe('gateway');
    await waitFor(() => expect(kindBlock()?.dataset.kind).toBe('gateway'));
    expect(visibleFields()).toEqual(FIELDS);
  });
});

describe('AC-27.c gateway fields', () => {
  it('ac27_c_empty_base_url_shows_the_missing_hint', async () => {
    await openAssistantSettings(gatewayAi({ gateway: { base_url: '' } }));
    const err = await find('settings-assistant-base-error');
    expect(text(err)).toMatch(/^Enter a base URL for .+ in Settings\.$/);
    expect(controlOf(await find('settings-assistant-base'), 'input').getAttribute('aria-invalid')).toBe('true');
  });

  it('ac27_c_base_url_edit_is_written', async () => {
    await openAssistantSettings(gatewayAi({ gateway: { base_url: '' } }));
    await enter(await find('settings-assistant-base'), GATEWAY_BASE);
    await waitFor(() => expect(writtenAi().gateway.base_url).toBe(GATEWAY_BASE));
    await waitFor(() => expect(one('settings-assistant-base-error')).toBeNull());
  });

  it('ac27_c_scheme_bearer_by_default_and_x_api_key_is_written', async () => {
    await openAssistantSettings({ provider: 'gateway', gateway: { base_url: GATEWAY_BASE } });
    const scheme = await find('settings-assistant-scheme');
    expect(text(selectOf(scheme).selectedOptions[0])).toBe(tr('en', 'settings-assistant-scheme-bearer'));
    expect(optionTexts(scheme)).toEqual([tr('en', 'settings-assistant-scheme-bearer'), tr('en', 'settings-assistant-scheme-x-api-key')]);
    await chooseText(scheme, tr('en', 'settings-assistant-scheme-x-api-key'));
    await waitFor(() => expect(writtenAi().gateway.auth_scheme).toBe('x_api_key'));
  });

  it('ac27_c_header_row_is_written_as_custom_headers', async () => {
    await openAssistantSettings({ provider: 'gateway', gateway: { base_url: GATEWAY_BASE } });
    await fireEvent.click(await find('settings-assistant-header-add'));
    const row = await waitFor(() => {
      const r = all('settings-assistant-header').at(-1);
      if (!r) throw new Error('no header row');
      return r;
    });
    await enter(await find('settings-assistant-header-name', row), 'X-Tenant');
    await enter(await find('settings-assistant-header-value', row), 't1');
    await waitFor(() => expect(writtenAi().gateway.custom_headers).toEqual({ 'X-Tenant': 't1' }));
  });

  it('ac27_c_credential_header_name_is_refused_in_place', async () => {
    await openAssistantSettings({ provider: 'gateway', gateway: { base_url: GATEWAY_BASE } });
    await fireEvent.click(await find('settings-assistant-header-add'));
    const row = await waitFor(() => {
      const r = all('settings-assistant-header').at(-1);
      if (!r) throw new Error('no header row');
      return r;
    });
    await enter(await find('settings-assistant-header-name', row), 'Authorization');
    await enter(await find('settings-assistant-header-value', row), 'Bearer sk-live');
    const err = await find('settings-assistant-header-error', row);
    expect(text(err)).toBe(codeText('en', 'ai.header_invalid', { name: 'Authorization' }));
    await settle(60);
    expect(settingsWrites().filter((s) => s.includes('Authorization'))).toEqual([]);
  });

  it('ac27_c_existing_header_shows_and_removes', async () => {
    await openAssistantSettings(gatewayAi());
    const rows = all('settings-assistant-header', await find('settings-assistant-headers'));
    expect(rows).toHaveLength(1);
    expect((controlOf(one('settings-assistant-header-name', rows[0])!, 'input') as HTMLInputElement).value).toBe('X-Tenant');
    expect((controlOf(one('settings-assistant-header-value', rows[0])!, 'input') as HTMLInputElement).value).toBe('team-a');
    await fireEvent.click(await find('settings-assistant-header-remove', rows[0]));
    await waitFor(() => expect(writtenAi().gateway.custom_headers ?? {}).toEqual({}));
  });
});

describe('AC-27.d key', () => {
  it('ac27_d_key_goes_to_secret_set_not_settings', async () => {
    await openAssistantSettings(gatewayAi(), { keyState: false });
    const field = controlOf<HTMLInputElement>(await find('settings-assistant-key'), 'input');
    expect(field.type).toBe('password');
    expect(field.getAttribute('autocomplete')).toBe('off');
    await enter(field, 'sk-x');
    await waitFor(() => expect(callCount('secret_set')).toBe(1));
    expect(lastCall('secret_set')).toEqual({ scope: { type: 'ai', provider: 'gateway' }, key: 'api_key', value: 'sk-x' });
    await settle(60);
    expect(settingsWrites().filter((s) => s.includes('sk-x'))).toEqual([]);
  });

  it('ac27_d_saved_key_shows_saved_and_remove_clears_it', async () => {
    await openAssistantSettings(gatewayAi(), { keyState: true });
    const saved = await find('settings-assistant-key-saved');
    expect(text(saved)).toBe(tr('en', 'settings-assistant-key-saved'));
    const remove = await find('settings-assistant-key-remove');
    expect(text(remove)).toBe(tr('en', 'settings-assistant-key-remove'));
    await fireEvent.click(remove);
    await waitFor(() => expect(callCount('secret_set')).toBe(1));
    expect(lastCall('secret_set')).toEqual({ scope: { type: 'ai', provider: 'gateway' }, key: 'api_key', value: '' });
  });

  it('ac27_d_key_state_is_asked_for_the_chosen_kind', async () => {
    await openAssistantSettings(gatewayAi());
    await waitFor(() => expect(callsOf('ai_key_state').some((c) => c.provider === 'gateway')).toBe(true));
  });
});

describe('AC-27.e other kinds', () => {
  it('ac27_e_anthropic_has_key_and_optional_base_url', async () => {
    await openAssistantSettings({ provider: 'anthropic', anthropic: { models: ['m-1'] } });
    await waitFor(() => expect(kindBlock()?.dataset.kind).toBe('anthropic'));
    expect(visibleFields()).toEqual(['settings-assistant-base', 'settings-assistant-key']);
    expect(one('settings-assistant-base-error')).toBeNull();
  });

  it('ac27_e_openai_has_base_url_and_key', async () => {
    await openAssistantSettings({ provider: 'openai', openai: { base_url: 'https://llm.example.com', models: ['m-1'] } });
    await waitFor(() => expect(kindBlock()?.dataset.kind).toBe('openai'));
    expect(visibleFields()).toEqual(['settings-assistant-base', 'settings-assistant-key']);
  });

  it('ac27_e_ollama_has_base_url_placeholder_and_no_key', async () => {
    await openAssistantSettings({ provider: 'ollama', ollama: { models: ['llama3.2'] } });
    await waitFor(() => expect(kindBlock()?.dataset.kind).toBe('ollama'));
    expect(visibleFields()).toEqual(['settings-assistant-base']);
    expect(controlOf(await find('settings-assistant-base'), 'input').getAttribute('placeholder')).toBe('http://127.0.0.1:11434');
  });

  it('ac27_e_switching_kind_swaps_the_fields', async () => {
    const popup = await openAssistantSettings(gatewayAi());
    await chooseText(popup, tr('en', 'settings-assistant-kind-ollama'));
    await waitFor(() => expect(kindBlock()?.dataset.kind).toBe('ollama'));
    expect(visibleFields()).toEqual(['settings-assistant-base']);
    expect(writtenAi().provider).toBe('ollama');
    expect(writtenAi().gateway.base_url).toBe(GATEWAY_BASE);
  });

  it('ac27_e_search_base_url_keeps_only_assistant', async () => {
    await openAssistantSettings(gatewayAi());
    const search = controlOf<HTMLInputElement>(await find('settings-search'), 'input');
    await fireEvent.input(search, { target: { value: 'base url' } });
    await settle(60);
    const visible = () =>
      Array.from(document.querySelectorAll<HTMLElement>('[data-testid^="settings-section-"]'))
        .filter((s) => shown(s))
        .map((s) => s.dataset.testid);
    await waitFor(() => expect(visible()).toEqual(['settings-section-assistant']));
  });
});

describe('AC-27.f no workspace', () => {
  it('ac27_f_key_disabled_with_hint_without_a_workspace', async () => {
    await openAssistantSettings(gatewayAi(), { keyState: errorInfo('engine.no_workspace') });
    const key = await find('settings-assistant-key');
    await waitFor(() => expect(isDisabled(key)).toBe(true));
    const hint = await find('settings-assistant-key-hint');
    expect(text(hint)).toBe(tr('en', 'settings-assistant-key-needs-workspace'));
    expect(text(hint)).toBe('Open a workspace to save the key');
    expect(one('settings-assistant-key-remove')).toBeNull();
  });
});
