// Ways into the assistant. The toolbar has no Assistant control (D67); the panel opens from the palette
// ("Toggle Assistant"), the View menu and ⌘⇧A (Ctrl+Shift+A elsewhere), and the same key closes it so it is
// no longer in the DOM. Explain appears on a failed response, on a status of 400 or more and when a test or
// assertion failed; it opens the panel with "Explain this error" and Review asks with `include_error: true`.
// A 2xx answer whose tests all pass (or that has none) shows no Explain.
//
// | Clause  | Tests |
// | AC-22.a | ac22_a_* (the full toolbar pin lives in `shell.test.ts`, T8) |
// | AC-22.b | ac22_b_* (`menu.rs` is pinned by `app/src-tauri/tests/menu.rs`, T8) |
// | AC-22.c | ac22_c_* |
// | AC-22.d | ac22_d_* |
// | AC-22.e | ac22_e_* |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { openRequest, sendActive } from '../harness';
import { activate, openPalette, option, paletteInput, query } from '../m2/helpers';
import {
  POST_JSON,
  arg,
  callCount,
  closeAll,
  emitEvent,
  errorInfo,
  find,
  lastCall,
  load,
  one,
  openMain,
  openPanel,
  postResponse,
  settle,
  testResult,
  text,
  toggleShortcut,
  tr,
  controlOf,
  valueOf,
  type Json,
} from './helpers';

afterEach(closeAll);

const assistantNodes = (): string[] =>
  Array.from(document.querySelectorAll('[data-testid*="assistant"]'))
    .map((e) => e.getAttribute('data-testid')!)
    .filter((id) => id !== 'resp-explain');

describe('AC-22.a toolbar', () => {
  it('ac22_a_no_assistant_control_in_the_toolbar', async () => {
    await openMain();
    const toolbar = await find('toolbar');
    const controls = Array.from(toolbar.querySelectorAll<HTMLElement>('button, [role="button"], a, input, select'));
    const named = controls.filter((c) => /assistant/i.test(c.dataset.testid ?? '') || /assistant/i.test(c.getAttribute('aria-label') ?? ''));
    expect(named).toEqual([]);
    expect(toolbar.querySelector('.glass-grp')).toBeNull();
    const space = toolbar.querySelector(':scope > .sp');
    if (space) {
      const after = Array.from(toolbar.querySelectorAll('button')).filter((b) => (space.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
      expect(after).toEqual([]);
    }
  });

  it('ac22_a_toolbar_stays_without_assistant_control_while_the_panel_is_open', async () => {
    await openMain();
    await openPanel();
    const toolbar = await find('toolbar');
    expect(Array.from(toolbar.querySelectorAll('[data-testid]')).filter((e) => /assistant/i.test(e.getAttribute('data-testid')!))).toEqual([]);
  });
});

describe('AC-22.b palette and View menu', () => {
  it('ac22_b_palette_lists_toggle_assistant_and_running_it_opens_the_panel', async () => {
    await openMain();
    await openPalette();
    await query('>Toggle Assistant');
    const row = await waitFor(() => {
      const o = option('toggle-assistant');
      if (!o) throw new Error('no toggle-assistant row');
      return o;
    });
    expect(text(row)).toContain(tr('en', 'palette-cmd-toggle-assistant'));
    expect(tr('en', 'palette-cmd-toggle-assistant')).toBe('Toggle Assistant');
    await activate(row);
    await fireEvent.keyDown(paletteInput(), { key: 'Enter' });
    await find('assistant-panel');
  });

  it('ac22_b_view_menu_command_toggles_the_panel', async () => {
    await openMain();
    await emitEvent('menu://command', { command: 'toggle-assistant' }, 'main');
    await find('assistant-panel');
    await emitEvent('menu://command', { command: 'toggle-assistant' }, 'main');
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    expect(tr('en', 'menu-view-assistant')).toBe('Assistant');
  });

  it('ac22_b_toggle_assistant_is_a_catalog_command', async () => {
    const commands = await load<Json>('lib/commands.ts');
    expect(commands.COMMAND_IDS).toContain('toggle-assistant');
  });
});

describe('AC-22.c shortcut', () => {
  it('ac22_c_default_binding_is_mod_shift_a', async () => {
    const shortcuts = await load<Json>('lib/shortcuts.ts');
    expect(shortcuts.effectiveBindings({}).get('toggle-assistant')).toEqual([{ key: 'a', code: 'KeyA', mod_key: true, alt: false, shift: true }]);
  });

  it('ac22_c_mod_shift_a_opens_then_closes_and_unmounts', async () => {
    await openMain();
    expect(assistantNodes()).toEqual([]);
    await openPanel();
    toggleShortcut();
    await waitFor(() => expect(one('assistant-panel')).toBeNull());
    expect(assistantNodes()).toEqual([]);
  });
});

/** Clicks Explain and checks the panel, the question and the Review call. */
async function explainAsks(): Promise<void> {
  await fireEvent.click(await find('resp-explain'));
  await find('assistant-panel');
  await waitFor(() => expect(valueOf(controlOf(one('assistant-question')!, 'input, textarea'))).toBe('Explain this error'));
  expect(tr('en', 'assistant-explain-question')).toBe('Explain this error');
  await fireEvent.click(await find('assistant-review'));
  await waitFor(() => expect(callCount('ai_prepare')).toBe(1));
  const ask = arg(lastCall('ai_prepare'), 'ask');
  expect(ask.include_error).toBe(true);
  expect(ask.question).toBe('Explain this error');
  expect(ask.request_id).toBe(POST_JSON);
}

describe('AC-22.d Explain', () => {
  it('ac22_d_status_500_shows_explain_and_asks_with_include_error', async () => {
    await openMain({ view: postResponse({ status: 500, reason: 'Internal Server Error', bodyText: '{"error":"boom"}' }) });
    await explainAsks();
  });

  it('ac22_d_failed_test_shows_explain_and_asks_with_include_error', async () => {
    await openMain({ view: postResponse({ tests: [testResult('Status == 200', true), testResult('$.json.email matches .+@.+', false)] }) });
    await explainAsks();
  });

  it('ac22_d_failed_send_shows_explain_and_asks_with_include_error', async () => {
    await openMain({ view: null });
    await openRequest(POST_JSON, true);
    const tab = await sendActive();
    await emitEvent(`response://${tab}`, 'Started');
    await emitEvent(`response://${tab}`, { Failed: errorInfo('http.connect', { url: 'https://httpbin.org/post' }) });
    await settle();
    await explainAsks();
  });

  it('ac22_d_status_400_is_enough_and_opens_the_closed_panel', async () => {
    await openMain({ view: postResponse({ status: 400, reason: 'Bad Request' }) });
    expect(one('assistant-panel')).toBeNull();
    await explainAsks();
  });
});

describe('AC-22.e no Explain on success', () => {
  it('ac22_e_200_with_passing_tests_has_no_explain', async () => {
    await openMain({ view: postResponse({ tests: [testResult('Status == 200', true), testResult('has email', true, 'script')] }) });
    await settle(60);
    expect(one('resp-explain')).toBeNull();
  });

  it('ac22_e_200_without_tests_has_no_explain', async () => {
    await openMain();
    await settle(60);
    expect(one('resp-explain')).toBeNull();
  });
});
