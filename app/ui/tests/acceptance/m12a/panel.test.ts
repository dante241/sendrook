// The panel's provider states. With the assistant off the panel says so and "Set Up in Settings…" opens
// Settings on its Assistant section; nothing is prepared or sent. The provider pop-up lists Off plus only the
// kinds that are configured (a gateway with a base URL, the others with at least one model), labelled by
// the Fluent contract; picking Claude writes `ai.provider "anthropic"`. A kind that needs a key without one
// shows the no-key state with the same Set Up button; Ollama needs no key and shows the composer.
//
// | Clause  | Tests |
// | AC-23.a | ac23_a_* |
// | AC-23.b | ac23_b_* |
// | AC-23.c | ac23_c_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import {
  GATEWAY_BASE,
  GATEWAY_HOST,
  SONNET,
  anthropicAi,
  arg,
  callCount,
  chooseText,
  closeAll,
  find,
  lastCall,
  one,
  openMain,
  openPanel,
  optionTexts,
  settle,
  shown,
  text,
  tr,
  writtenAi,
} from './helpers';

afterEach(closeAll);

const CLAUDE = () => tr('en', 'assistant-provider-anthropic');
const OFF = () => tr('en', 'assistant-provider-off');

describe('AC-23.a assistant off', () => {
  it('ac23_a_off_state_with_setup_and_no_composer', async () => {
    await openMain({ ai: null });
    const panel = await openPanel();
    const off = await find('assistant-off', panel);
    expect(text(off)).toContain(tr('en', 'assistant-off-title'));
    expect(text(off)).toContain(tr('en', 'assistant-off-body'));
    expect(shown(await find('assistant-setup', panel))).toBe(true);
    expect(one('assistant-review')).toBeNull();
  });

  it('ac23_a_setup_opens_settings_on_the_assistant_section', async () => {
    await openMain({ ai: null });
    await openPanel();
    await fireEvent.click(await find('assistant-setup'));
    await waitFor(() => expect(callCount('window_open_settings')).toBe(1));
    expect(arg(lastCall('window_open_settings'), 'section')).toBe('assistant');
    expect(text(one('assistant-setup'))).toBe(tr('en', 'assistant-setup'));
  });

  it('ac23_a_off_never_prepares_or_sends', async () => {
    await openMain({ ai: null });
    await openPanel();
    await fireEvent.click(await find('assistant-setup'));
    await settle(60);
    expect(callCount('ai_prepare')).toBe(0);
    expect(callCount('ai_send')).toBe(0);
  });
});

describe('AC-23.b provider pop-up', () => {
  it('ac23_b_lists_off_and_only_configured_kinds', async () => {
    await openMain({ ai: anthropicAi({ anthropic: { models: ['m-1'] }, gateway: { base_url: '' }, openai: { models: [] } }) });
    const popup = await find('assistant-provider', await openPanel());
    await waitFor(() => expect([...optionTexts(popup)].sort()).toEqual([CLAUDE(), OFF()].sort()));
    expect(CLAUDE()).toBe('Claude · your key');
    expect(OFF()).toBe('Off');
  });

  it('ac23_b_gateway_with_base_url_is_listed_by_host', async () => {
    await openMain({ ai: anthropicAi({ anthropic: { models: [SONNET] }, gateway: { base_url: GATEWAY_BASE } }) });
    const popup = await find('assistant-provider', await openPanel());
    const gateway = tr('en', 'assistant-provider-gateway', { host: GATEWAY_HOST });
    expect(gateway).toBe(`Gateway · ${GATEWAY_HOST}`);
    await waitFor(() => expect([...optionTexts(popup)].sort()).toEqual([CLAUDE(), OFF(), gateway].sort()));
  });

  it('ac23_b_ollama_and_openai_with_models_are_listed', async () => {
    await openMain({ ai: anthropicAi({ openai: { base_url: 'https://llm.example.com', models: ['gpt-x'] }, ollama: { models: ['llama3.2'] } }) });
    const popup = await find('assistant-provider', await openPanel());
    await waitFor(() =>
      expect([...optionTexts(popup)].sort()).toEqual([CLAUDE(), OFF(), tr('en', 'assistant-provider-openai'), tr('en', 'assistant-provider-ollama')].sort()),
    );
  });

  it('ac23_b_choosing_claude_writes_provider_anthropic', async () => {
    await openMain({ ai: { anthropic: { models: [SONNET] } } });
    const popup = await find('assistant-provider', await openPanel());
    await chooseText(popup, CLAUDE());
    await waitFor(() => expect(callCount('settings_set')).toBeGreaterThan(0));
    expect(writtenAi().provider).toBe('anthropic');
    expect(writtenAi().anthropic.models).toEqual([SONNET]);
  });
});

describe('AC-23.c key states', () => {
  it('ac23_c_anthropic_without_key_shows_no_key_and_setup', async () => {
    await openMain({ keyState: false });
    const panel = await openPanel();
    const noKey = await find('assistant-no-key', panel);
    expect(text(noKey)).toContain(tr('en', 'assistant-no-key-title', { provider: tr('en', 'assistant-name-anthropic') }));
    await find('assistant-setup', panel);
    expect(one('assistant-review')).toBeNull();
    await waitFor(() => expect(callCount('ai_key_state')).toBeGreaterThan(0));
    expect(arg(lastCall('ai_key_state'), 'provider')).toBe('anthropic');
  });

  it('ac23_c_ollama_shows_the_composer_without_a_key', async () => {
    await openMain({ ai: { provider: 'ollama', ollama: { models: ['llama3.2'] } }, keyState: false });
    const panel = await openPanel();
    await find('assistant-question', panel);
    await find('assistant-review', panel);
    expect(one('assistant-no-key')).toBeNull();
    expect(one('assistant-off')).toBeNull();
  });
});
