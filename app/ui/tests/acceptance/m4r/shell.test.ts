// Main window shell: sidebar + content with one toolbar row holding the tab bar, panes and status bar
// (AC-13), the status bar items and their colours (AC-14) and the environment pop-up with its colour
// (AC-10.c–e).
//
// | Clause  | Tests |
// | AC-10.c | ac10_c_status_env_is_a_native_popup_selecting_once |
// | AC-10.d | ac10_d_production_red_dev_plain |
// | AC-10.e | ac10_e_no_active_environment_label |
// | AC-13.a | ac13_a_window_layout_order, ac13_a_traffic_lights_when_sidebar_hidden |
// | AC-13.b | ac13_b_no_request_title_actions_run, ac13_b_no_subtitle_when_dirty, ac13_b_title_kept_for_environments_docs_selection |
// | AC-13.c | ac13_c_sidebar_toggle_in_side_top |
// | AC-13.d | ac13_d_no_titlebar_toolbar_drags |
// | AC-13.e | ac13_e_inactive_window_marker |
// | AC-13.f | ac13_f_macos_window_config |
// | AC-13.h | ac13_h_no_tab_empty_pane_no_console_error |
// | AC-14.a | ac14_a_status_bar_order |
// | AC-14.b | ac14_b_proxy_label_per_mode |
// | AC-14.c | ac14_c_manual_without_url |
// | AC-14.d | ac14_d_stack_toggle_label_and_shortcut |
// | AC-14.e | ac14_e_console_toggle_pressed_state |
// | AC-14.i | ac14_i_env_pill_tint, ac14_i_env_tint_contrast, ac14_i_workspace_avatar, ac14_i_no_environment_pill_light_grey_normal_text, ac14_i_proxy_dot, ac14_i_console_badge |

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { selectors } from '../design-css';
import { MAC, appInfo, callCount, contextMenu, emitEvent, errorInfo, one, openRequest, press, responseView, row, rows, sendActive, shown, tr, userSettings } from '../harness';
import { network } from '../m3b/helpers';
import {
  ENV,
  ID,
  Tokens,
  bootShop,
  calledTimes,
  choose,
  click,
  componentsSheet,
  find,
  lastArg,
  load,
  mustRead,
  optionValues,
  ratio,
  selectOf,
  settle,
  shopEnv,
  text,
} from './helpers';

type Json = any;

function before(a: Element, b: Element): boolean {
  return Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
}

describe('window layout', () => {
  it('ac13_a_window_layout_order', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const win = await find('window');
    const sidebar = await find('sidebar', win);
    expect(sidebar.tagName).toBe('ASIDE');
    const ids = ['toolbar', 'request-pane', 'status-bar'];
    const order = ids.map((id) => one(id, win)!);
    order.forEach((el, i) => expect(el, ids[i]).not.toBeNull());
    for (let i = 1; i < order.length; i++) expect(before(order[i - 1], order[i])).toBe(true);
    for (const el of order) expect(sidebar.contains(el)).toBe(false);
    expect(one('request-pane')!.contains(one('url-bar'))).toBe(true);
    // D62: the tabs are in the toolbar row; D67: no window action cluster ends it.
    const toolbar = order[0];
    const tabbar = one('tabbar', toolbar)!;
    expect(tabbar).not.toBeNull();
    for (const id of ['toolbar-palette', 'toolbar-snippet', 'toolbar-inspector']) expect(one(id), id).toBeNull();
    expect(toolbar.querySelector('.glass-grp, [role="toolbar"]')).toBeNull();
    const space = toolbar.querySelector(':scope > .sp')!;
    expect(before(tabbar, space)).toBe(true);
    expect(Array.from(toolbar.querySelectorAll('button')).filter((b) => before(space, b))).toEqual([]);
  });

  it('ac13_a_traffic_lights_when_sidebar_hidden', async () => {
    await bootShop({ info: appInfo({ platform: 'macos', appearance: null }) });
    await openRequest(ID.list, true);
    const toolbar = await find('toolbar');
    await click('sidebar-toggle');
    await waitFor(() => expect(one('sidebar')).toBeNull());
    await waitFor(() => expect(toolbar.style.paddingInlineStart).toBe('var(--w-traffic)'));
    // The row starts with the sidebar toggle; the first tab comes after it, clear of the lights.
    expect(toolbar.firstElementChild).toBe(one('sidebar-toggle'));
    expect(before(one('sidebar-toggle')!, one('tab', toolbar)!)).toBe(true);
  });

  it('ac13_b_no_request_title_actions_run', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const toolbar = await find('toolbar');
    await waitFor(() => expect(text(document.querySelector('[data-testid="tab"][data-active]'))).toContain('List users'));
    expect(one('toolbar-title')).toBeNull();
    expect(one('toolbar-subtitle')).toBeNull();
    // The request is named by its tab, which sits in the toolbar row.
    expect(toolbar.contains(document.querySelector('[data-testid="tab"][data-active]'))).toBe(true);
    // D67: no palette, snippet or inspector button in the toolbar; each stays reachable.
    for (const id of ['toolbar-palette', 'toolbar-snippet', 'toolbar-inspector']) expect(one(id), id).toBeNull();
    const ids = Array.from(document.querySelectorAll('[data-testid]')).map((e) => e.getAttribute('data-testid')!);
    expect(ids.filter((id) => /assistant/i.test(id))).toEqual([]);
    // Palette: Mod+K and the View menu.
    press('k', { mod: true, code: 'KeyK' }, document.body);
    await find('palette-input');
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(one('palette-input')).toBeNull());
    await emitEvent('menu://command', { command: 'palette' });
    await find('palette-input');
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(one('palette-input')).toBeNull());
    // Snippet: the </> button in the section tab row.
    const snippet = await find('request-snippet');
    expect(snippet.closest('[role="tablist"], .utabs, .bar')).not.toBeNull();
    await fireEvent.click(snippet);
    await find('snippet-copy');
    await fireEvent.keyDown(document.activeElement ?? document.body, { key: 'Escape' });
    await waitFor(() => expect(one('snippet-copy')).toBeNull());
    // D49: the inspector shows and hides the response pane, from the View menu and with Mod+Alt+B.
    expect(one('response-viewer')).not.toBeNull();
    await emitEvent('menu://command', { command: 'toggle-inspector' });
    await waitFor(() => expect(one('response-viewer')).toBeNull());
    press('b', { mod: true, alt: true, code: 'KeyB' }, document.body);
    await waitFor(() => expect(one('response-viewer')).not.toBeNull());
  });

  it('ac13_b_no_subtitle_when_dirty', async () => {
    await bootShop({ dirty: [ID.list] });
    await openRequest(ID.list, true);
    await waitFor(() => expect(document.querySelector('[data-testid="tab"][data-active]')?.hasAttribute('data-dirty')).toBe(true));
    expect(one('toolbar-title')).toBeNull();
    expect(one('toolbar-subtitle')).toBeNull();
  });

  it('ac13_b_title_kept_for_environments_docs_selection', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    for (let round = 0; round < 3; round++) {
      for (const r of rows()) if (r.getAttribute('aria-expanded') === 'false') await fireEvent.click(r.querySelector('[data-testid="tree-toggle"]') ?? r);
      await settle();
    }
    await fireEvent.click(await row(ID.list));
    await fireEvent.click(await row(ID.login), { metaKey: MAC, ctrlKey: !MAC });
    await waitFor(() => expect(text(one('toolbar-title'))).toBe(tr('en', 'app-toolbar-selected', { count: 2 })));
    expect(text(one('toolbar-subtitle'))).not.toBe('');

    await click('sidebar-view-environments');
    await find('environments-view');
    await waitFor(() => expect(text(one('toolbar-title'))).not.toBe(''));
    expect(text(one('toolbar-subtitle'))).not.toBe('');

    await click('sidebar-view-collections');
    await contextMenu(await row(ID.users), 'ctx-collection-docs');
    await find('docs-view');
    await waitFor(() => expect(text(one('toolbar-title'))).toBe('Users'));
    expect(text(one('toolbar-subtitle'))).toBe(tr('en', 'docs-subtitle'));
  });

  it('ac13_c_sidebar_toggle_in_side_top', async () => {
    await bootShop();
    const toggle = await find('sidebar-toggle');
    expect(toggle.closest('.side-top, [data-testid="side-top"]')).not.toBeNull();
    await fireEvent.click(toggle);
    await waitFor(() => expect(shown(one('sidebar'))).toBe(false));
  });

  it('ac13_d_no_titlebar_toolbar_drags', async () => {
    await bootShop();
    const toolbar = await find('toolbar');
    expect(one('titlebar')).toBeNull();
    expect(one('app-chrome')).toBeNull();
    expect(toolbar.hasAttribute('data-tauri-drag-region')).toBe(true);
    // The free space of the row drags the window; the tab strip does not.
    await openRequest(ID.list, true);
    const space = toolbar.querySelector(':scope > .sp')!;
    expect(space.hasAttribute('data-tauri-drag-region')).toBe(true);
    expect(before(one('tab-add', toolbar)!, space)).toBe(true);
    expect(one('tabbar', toolbar)!.hasAttribute('data-tauri-drag-region')).toBe(false);
  });

  it('ac13_e_inactive_window_marker', async () => {
    await bootShop();
    const root = document.documentElement;
    await emitEvent('tauri://blur', null);
    window.dispatchEvent(new Event('blur'));
    await waitFor(() => expect(root.hasAttribute('data-window-inactive')).toBe(true));
    await emitEvent('tauri://focus', null);
    window.dispatchEvent(new Event('focus'));
    await waitFor(() => expect(root.hasAttribute('data-window-inactive')).toBe(false));
  });

  it('ac13_f_macos_window_config', () => {
    const conf = JSON.parse(mustRead('app/src-tauri/tauri.macos.conf.json'));
    const windows: Json[] = conf.app?.windows ?? conf.tauri?.windows ?? [];
    expect(windows.length).toBeGreaterThan(0);
    for (const w of windows) {
      expect(w.titleBarStyle).toBe('Overlay');
      expect(w.transparent).toBe(true);
      const effects: string[] = w.windowEffects?.effects ?? [];
      expect(effects.map((e) => e.toLowerCase())).toContain('sidebar');
      const { x, y } = w.trafficLightPosition ?? {};
      for (const v of [x, y]) {
        expect(v).toBeGreaterThanOrEqual(14);
        expect(v).toBeLessThanOrEqual(28);
      }
    }
  });

  it('ac13_h_no_tab_empty_pane_no_console_error', async () => {
    const errors = vi.spyOn(console, 'error');
    try {
      await bootShop();
      const pane = await find('request-pane');
      await find('toolbar');
      expect(one('toolbar-title')).toBeNull();
      expect(one('url-bar', pane)).toBeNull();
      expect(pane.querySelector('.empty, .side-empty')).not.toBeNull();
      expect(errors).not.toHaveBeenCalled();
    } finally {
      errors.mockRestore();
    }
  });
});

describe('status bar', () => {
  it('ac14_a_status_bar_order', async () => {
    await bootShop();
    const { notify } = await load<any>('lib/stores/notify.ts');
    notify.status('notify-moved-to-trash', { count: 1 }, { undo: async () => undefined });
    const bar = await find('status-bar');
    await find('status-message', bar);
    const want = ['status-workspace', 'status-env', 'status-proxy', 'status-message', 'status-stack', 'console-toggle'];
    const seen = Array.from(bar.querySelectorAll('[data-testid]'))
      .map((e) => e.getAttribute('data-testid')!)
      .filter((id) => want.includes(id));
    expect([...new Set(seen)]).toEqual(want);
    expect(one('status-settings')).toBeNull();
  });

  it('ac14_b_proxy_label_per_mode', async () => {
    const cases: [Json, string][] = [
      [{ proxy_mode: 'off' }, 'Proxy: Off'],
      [{ proxy_mode: 'system' }, 'Proxy: System'],
      [{ proxy_mode: 'pac', pac_url: 'http://wpad/proxy.pac' }, 'Proxy: PAC'],
      [{ proxy_mode: 'env' }, 'Proxy: Environment'],
      [{ proxy_mode: 'manual', proxy_url: 'http://user@proxy.local:8080' }, 'Proxy: proxy.local:8080'],
    ];
    for (const [net, label] of cases) {
      await bootShop({ settings: userSettings({ network: network(net), onboarding_seen: true }) });
      await waitFor(() => expect(text(one('status-proxy')), JSON.stringify(net)).toBe(label));
    }
  });

  it('ac14_c_manual_without_url', async () => {
    for (const proxy_url of [null, '']) {
      await bootShop({ settings: userSettings({ network: network({ proxy_mode: 'manual', proxy_url }), onboarding_seen: true }) });
      await waitFor(() => expect(text(one('status-proxy'))).toBe('Proxy: Manual'));
    }
  });

  it('ac14_d_stack_toggle_label_and_shortcut', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const stack = await find('status-stack');
    const first = text(stack);
    expect(['Stack Panes', 'Side by Side']).toContain(first);
    expect(stack.getAttribute('aria-keyshortcuts')).toBe(MAC ? 'Meta+Alt+L' : 'Control+Alt+L');
    await fireEvent.click(stack);
    await waitFor(() => expect(text(one('status-stack'))).toBe(first === 'Stack Panes' ? 'Side by Side' : 'Stack Panes'));
  });

  it('ac14_e_console_toggle_pressed_state', async () => {
    await bootShop();
    const toggle = await find('console-toggle');
    expect(toggle.closest('[data-testid="status-bar"]')).not.toBeNull();
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(toggle);
    await find('console-panel');
    expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(one('console-toggle')!);
    await waitFor(() => expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('false'));
  });
});

describe('status bar colours', () => {
  const tint = (el: Element) => Array.from(el.classList).find((c) => c.startsWith('tint-'));

  it('ac14_i_env_pill_tint', async () => {
    for (const [active, want, colour] of [
      [ENV.prod, 'tint-red', 'red'],
      [ENV.dev, 'tint-gray', null],
      [null, 'tint-gray', null],
    ] as const) {
      await bootShop({ envSnapshot: shopEnv(active) });
      const env = await find('status-env');
      await waitFor(() => expect(tint(env), String(active)).toBe(want));
      expect(env.getAttribute('data-env-color')).toBe(colour);
    }
  });

  it('ac14_i_env_tint_contrast', () => {
    const kit = componentsSheet();
    for (const c of ['green', 'amber', 'red', 'gray']) {
      const rule = kit.find((r) => selectors(r).includes(`.bar.bot .pop.env.tint-${c}`));
      expect(rule, c).toBeDefined();
      const decl = (prop: string) => rule!.decls.find((d) => d.prop === prop)!.value.match(/^var\((--[\w-]+)\)$/)![1];
      for (const theme of ['light', 'dark'] as const) {
        const tokens = new Tokens({ theme });
        const ground = tokens.solid(decl('background'), '--bg');
        const r = ratio(tokens.color(decl('color')), ground);
        expect(r, `${c} ${theme}`).toBeGreaterThanOrEqual(4.5);
        // The tint shows as a coloured pill on the bar, Production most of all.
        if (c === 'red') expect(ratio(ground, tokens.solid('--bg')), theme).toBeGreaterThan(1.1);
      }
    }
  });

  it('ac14_i_workspace_avatar', async () => {
    await bootShop();
    const avatar = await find('status-ws-avatar', await find('status-workspace'));
    const head = await find('ws-initials');
    expect(text(avatar)).toBe(text(head));
    expect(tint(avatar)).toMatch(/^tint-/);
    expect(tint(avatar)).toBe(tint(head));
    // D66: the colour comes from the workspace name, a vivid palette colour with initials at 4.5:1.
    const { avatarColor } = await load<{ avatarColor(name: string): string }>('lib/components/workspace/switching.ts');
    expect(tint(head)).toBe(`tint-${avatarColor('Demo WS')}`);
    const kit = componentsSheet();
    const fgRule = kit.find((r) => selectors(r).includes('.ws-ico'));
    const fg = fgRule!.decls.find((d) => d.prop === 'color')!.value.match(/^var\((--[\w-]+)\)$/)![1];
    const colours = new Set(Array.from({ length: 64 }, (_, i) => avatarColor(`Workspace ${i}`)));
    expect(colours.size).toBeGreaterThanOrEqual(6);
    for (const c of colours) {
      expect(c, 'no grey avatar').not.toMatch(/gr[ae]y|graphite/);
      const rule = kit.find((r) => selectors(r).includes(`.ws-ico.tint-${c}`));
      expect(rule, c).toBeDefined();
      const bg = rule!.decls.find((d) => d.prop === 'background')!.value.match(/^var\((--[\w-]+)\)$/)![1];
      for (const theme of ['light', 'dark'] as const) {
        const tokens = new Tokens({ theme });
        expect(ratio(tokens.color(fg), tokens.solid(bg)), `${c} ${theme}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('ac14_i_no_environment_pill_light_grey_normal_text', () => {
    const kit = componentsSheet();
    const rule = kit.find((r) => selectors(r).includes('.bar.bot .pop.env.tint-gray'))!;
    const decl = (prop: string) => rule.decls.find((d) => d.prop === prop)!.value.match(/^var\((--[\w-]+)\)$/)![1];
    for (const theme of ['light', 'dark'] as const) {
      const tokens = new Tokens({ theme });
      // Normal text colour on a very light grey: barely apart from the bar, nowhere near a dark pill.
      expect(tokens.color(decl('color')), theme).toEqual(tokens.color('--fg'));
      const pill = tokens.solid(decl('background'), '--bg');
      expect(ratio(pill, tokens.solid('--bg')), theme).toBeLessThan(1.3);
      expect(ratio(tokens.color('--fg'), pill), theme).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('ac14_i_proxy_dot', async () => {
    const cases: [Json, string][] = [
      [{ proxy_mode: 'off' }, 'gray'],
      [{ proxy_mode: 'system' }, 'green'],
      [{ proxy_mode: 'pac', pac_url: 'http://wpad/proxy.pac' }, 'green'],
      [{ proxy_mode: 'env' }, 'green'],
      [{ proxy_mode: 'manual', proxy_url: 'http://proxy.local:8080' }, 'amber'],
    ];
    for (const [net, colour] of cases) {
      await bootShop({ settings: userSettings({ network: network(net), onboarding_seen: true }) });
      const dot = await find('status-proxy-dot', await find('status-proxy'));
      await waitFor(() => expect(dot.classList.contains(`env-${colour}`), JSON.stringify(net)).toBe(true));
    }
  });

  it('ac14_i_console_badge', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const finish = async (event: Json) => {
      const tab = await sendActive();
      await emitEvent(`response://${tab}`, 'Started');
      await emitEvent(`response://${tab}`, event);
    };
    // 0 unseen: no badge.
    await finish({ Completed: responseView() });
    await settle(50);
    expect(one('console-badge')).toBeNull();
    await finish({ Completed: responseView({ warnings: [{ code: 'http.insecure', message: 'TLS not verified' }] }) });
    await waitFor(() => expect(one('console-badge')?.getAttribute('data-level')).toBe('warn'));
    await finish({ Failed: errorInfo('http.connect') });
    await waitFor(() => expect(one('console-badge')?.getAttribute('data-level')).toBe('err'));
    expect(text(one('console-badge'))).toBe('1');
    await click('console-toggle');
    await find('console-panel');
    await waitFor(() => expect(one('console-badge')).toBeNull());
    expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('true');
    const pressed = componentsSheet().find((r) => selectors(r).some((s) => s.includes('[aria-pressed=true]') && s.includes('console-panel')));
    expect(pressed?.decls.find((d) => d.prop === 'background')?.value).toBe('var(--accent)');
    await click('console-toggle');
    await waitFor(() => expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('false'));
    expect(one('console-badge')).toBeNull();
  });
});

describe('environment pop-up', () => {
  it('ac10_c_status_env_is_a_native_popup_selecting_once', async () => {
    await bootShop({ envSnapshot: shopEnv(null) });
    const env = await find('status-env');
    expect(optionValues(env)).toEqual(['', ENV.dev, ENV.prod]);
    expect(selectOf(env).options[0].textContent?.trim()).toBe('No Environment');
    await choose(env, ENV.dev);
    await calledTimes('env_select', 1);
    const id = lastArg('env_select', 'id');
    expect(id).toBe(ENV.dev);
  });

  it('ac10_d_production_red_dev_plain', async () => {
    await bootShop({ envSnapshot: shopEnv(ENV.prod) });
    await waitFor(() => expect(one('status-env')!.getAttribute('data-env-color')).toBe('red'));
    await bootShop({ envSnapshot: shopEnv(ENV.dev) });
    await waitFor(() => expect(selectOf(one('status-env')!).value).toBe(ENV.dev));
    expect(one('status-env')!.getAttribute('data-env-color') ?? '').not.toBe('red');
  });

  it('ac10_e_no_active_environment_label', async () => {
    await bootShop({ envSnapshot: shopEnv(null) });
    const select = selectOf(await find('status-env'));
    await waitFor(() => expect(select.value).toBe(''));
    expect(select.selectedOptions[0].textContent?.trim()).toBe('No Environment');
    expect(callCount('env_select')).toBe(0);
  });
});
