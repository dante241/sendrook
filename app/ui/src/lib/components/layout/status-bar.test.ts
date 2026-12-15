// The status bar (AC-14, AC-10.c–e): item order, the environment pop-up tinted by its colour, the
// workspace tile, the proxy label and state dot from the network settings, the orientation and console
// toggles with the unseen errors and warnings badge; driven through the mounted App.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ID, emitEvent, errorInfo, one, openRequest, responseView, sendActive, tr, userSettings } from '../../../../tests/acceptance/harness';
import { network } from '../../../../tests/acceptance/m3b/helpers';
import { ENV, bootShop, calledTimes, choose, find, selectOf, settle, shopEnv, text } from '../../../../tests/acceptance/m4r/helpers';
import { console as consolePanel } from '../../stores/console';
import { notify } from '../../stores/notify';

type Json = any;

afterEach(async () => {
  // Opening the console marks everything seen: no unseen count leaks into the next test.
  await consolePanel.open();
  consolePanel.close();
  notify.clear();
  vi.restoreAllMocks();
});

const withNetwork = (net: Json, patch: Json = {}) =>
  bootShop({ settings: userSettings({ network: network(net), onboarding_seen: true, ...patch }) });

describe('status bar items', () => {
  it('lists workspace, env, variables peek, proxy, message, stack and console in that order, with no settings button', async () => {
    await bootShop();
    notify.status('notify-moved-to-trash', { count: 1 }, { undo: async () => undefined });
    const bar = await find('status-bar');
    await find('status-message', bar);
    const ids = Array.from(bar.children).map((e) => e.getAttribute('data-testid'));
    expect(ids.filter(Boolean)).toEqual(['status-workspace', 'status-env', 'status-env-peek', 'status-proxy', 'status-message', 'status-stack', 'console-toggle']);
    expect(bar.querySelector('[aria-label="Settings"], [title="Settings"], [data-testid="status-settings"]')).toBeNull();
    expect(Array.from(bar.querySelectorAll('button')).map(text)).not.toContain('Settings');
  });

  it('the toolbar no longer carries an environment selector', async () => {
    await bootShop();
    const toolbar = await find('toolbar');
    await find('status-env');
    expect(toolbar.querySelector('select')).toBeNull();
    expect(one('env-select')).toBeNull();
    expect(one('env-manage')).toBeNull();
  });
});

describe('status-proxy', () => {
  it.each([
    [{ proxy_mode: 'manual', proxy_url: 'http://user:pw@proxy.corp:8080/path' }, 'Proxy: proxy.corp:8080'],
    [{ proxy_mode: 'manual', proxy_url: 'socks5://proxy.corp:1080' }, 'Proxy: proxy.corp:1080'],
    [{ proxy_mode: 'manual', proxy_url: 'user@proxy.corp:3128' }, 'Proxy: proxy.corp:3128'],
    [{ proxy_mode: 'manual', proxy_url: '   ' }, 'Proxy: Manual'],
  ])('manual %j reads %s', async (net, label) => {
    await withNetwork(net);
    await waitFor(() => expect(text(one('status-proxy'))).toBe(label));
  });

  it('follows a settings change from another window', async () => {
    await withNetwork({ proxy_mode: 'off' });
    await waitFor(() => expect(text(one('status-proxy'))).toBe('Proxy: Off'));
    const next = userSettings({ network: network({ proxy_mode: 'pac', pac_url: 'http://wpad/p.pac' }), onboarding_seen: true });
    await emitEvent('settings://changed', { settings: next, revision: 9 });
    await waitFor(() => expect(text(one('status-proxy'))).toBe('Proxy: PAC'));
  });

  it('is translated in vi', async () => {
    await withNetwork({ proxy_mode: 'env' }, { language: 'vi' });
    await waitFor(() => expect(text(one('status-proxy'))).toBe(tr('vi', 'status-proxy-env')));
    expect(tr('vi', 'status-proxy-env')).not.toBe(tr('en', 'status-proxy-env'));
  });
});

describe('status-env', () => {
  it('shows the active environment name with its colour dot; red marks the button', async () => {
    await bootShop({ envSnapshot: shopEnv(ENV.prod) });
    const env = await find('status-env');
    await waitFor(() => expect(env.getAttribute('data-env-color')).toBe('red'));
    expect(env.classList.contains('prod')).toBe(true);
    expect(env.querySelector('.dotc')!.classList.contains('env-red')).toBe(true);
    expect(text(env.querySelector('.face'))).toBe('Production');
  });

  it('an environment without colour gets a gray dot and no colour attribute', async () => {
    await bootShop({ envSnapshot: shopEnv(ENV.dev) });
    const env = await find('status-env');
    await waitFor(() => expect(selectOf(env).value).toBe(ENV.dev));
    expect(env.hasAttribute('data-env-color')).toBe(false);
    expect(env.classList.contains('prod')).toBe(false);
    expect(env.querySelector('.dotc')!.classList.contains('env-gray')).toBe(true);
  });

  it('choosing "No Environment" sends env_select with null and clears the colour', async () => {
    const { world } = await bootShop({ envSnapshot: shopEnv(ENV.prod) });
    const env = await find('status-env');
    await waitFor(() => expect(env.getAttribute('data-env-color')).toBe('red'));
    await choose(env, '');
    await calledTimes('env_select', 1);
    expect(world.envSnapshot.active).toBeNull();
    await waitFor(() => expect(env.hasAttribute('data-env-color')).toBe(false));
    expect(text(env.querySelector('.face'))).toBe('No Environment');
  });

  it('a failed switch puts the shown choice back on the real active environment', async () => {
    await bootShop({
      envSnapshot: shopEnv(ENV.dev),
      handlers: {
        env_select: () => {
          throw errorInfo('vars.stale_revision');
        },
      },
    });
    const env = await find('status-env');
    await waitFor(() => expect(selectOf(env).value).toBe(ENV.dev));
    await choose(env, ENV.prod);
    await calledTimes('env_select', 1);
    await waitFor(() => expect(selectOf(env).value).toBe(ENV.dev));
    expect(env.hasAttribute('data-env-color')).toBe(false);
  });

  it('the select is labelled and the first option is translated in vi', async () => {
    await bootShop({ envSnapshot: shopEnv(null), settings: userSettings({ language: 'vi', onboarding_seen: true }) });
    const select = selectOf(await find('status-env'));
    await waitFor(() => expect(select.options[0].textContent?.trim()).toBe(tr('vi', 'status-env-none')));
    expect((select.getAttribute('aria-label') ?? '').trim()).not.toBe('');
  });
});

describe('status-stack and console-toggle', () => {
  it('status-stack flips the orientation and saves it', async () => {
    const { world } = await bootShop();
    const stack = await find('status-stack');
    const side = world.settings.layout.orientation === 'Vertical';
    expect(text(stack)).toBe(side ? 'Stack Panes' : 'Side by Side');
    await fireEvent.click(stack);
    await waitFor(() => expect(world.settings.layout.orientation).toBe(side ? 'Horizontal' : 'Vertical'));
    await waitFor(() => expect(text(one('status-stack'))).toBe(side ? 'Side by Side' : 'Stack Panes'));
  });

  it('console-toggle is pressed while the console is open', async () => {
    await bootShop();
    const toggle = await find('console-toggle');
    expect(toggle.getAttribute('aria-controls')).toBe('console-panel');
    expect(toggle.getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(toggle);
    await find('console-panel');
    await waitFor(() => expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('true'));
    await fireEvent.click(one('console-toggle')!);
    await settle();
    expect(one('console-panel')).toBeNull();
    expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('false');
  });
});

describe('colours', () => {
  const tint = (el: Element) => Array.from(el.classList).find((c) => c.startsWith('tint-'));

  it.each([
    ['Production', ENV.prod, 'tint-red'],
    ['an environment without colour', ENV.dev, 'tint-gray'],
    ['no environment', null, 'tint-gray'],
  ])('the env pill of %s is tinted %s', async (_, active, expected) => {
    await bootShop({ envSnapshot: shopEnv(active) });
    const env = await find('status-env');
    await waitFor(() => expect(tint(env)).toBe(expected));
    expect(env.querySelectorAll('[class*="tint-"]')).toHaveLength(0);
  });

  it('the workspace chip is the switcher, out of the title bar', async () => {
    await bootShop();
    const button = await find('ws-button', await find('status-workspace'));
    expect(text(await find('ws-initials', button))).toMatch(/^D/);
    expect(tint(await find('ws-initials', button))).toMatch(/^tint-/);
    expect(document.querySelector('[data-testid="side-top"] [data-testid="ws-button"]')).toBeNull();
  });

  it.each([
    ['off', 'gray'],
    ['system', 'green'],
    ['pac', 'green'],
    ['env', 'green'],
    ['manual', 'amber'],
  ])('proxy %s has a %s dot', async (mode, colour) => {
    await withNetwork({ proxy_mode: mode, proxy_url: mode === 'manual' ? 'http://proxy.corp:8080' : null });
    const proxy = await find('status-proxy');
    await waitFor(() => expect(proxy.getAttribute('data-proxy-color')).toBe(colour));
    const dot = await find('status-proxy-dot', proxy);
    expect(dot.classList.contains(`env-${colour}`)).toBe(true);
    expect(dot.getAttribute('aria-hidden')).toBe('true');
  });
});

describe('console badge', () => {
  const badge = () => one('console-badge');

  /** Sends the open request and finishes it with `event` (`Failed` or `Completed`). */
  async function send(event: Json) {
    const tab = await sendActive();
    await emitEvent(`response://${tab}`, 'Started');
    await emitEvent(`response://${tab}`, event);
  }

  it('shows nothing while nothing is unseen', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    await send({ Completed: responseView() });
    await settle(50);
    expect(badge()).toBeNull();
  });

  it('counts unseen errors in red, clears on opening the console, and the open toggle is accented', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    await send({ Failed: errorInfo('http.connect') });
    await waitFor(() => expect(text(badge())).toBe('1'));
    expect(badge()!.classList.contains('err')).toBe(true);
    expect(badge()!.getAttribute('data-level')).toBe('err');
    await send({ Failed: errorInfo('http.connect') });
    await waitFor(() => expect(text(badge())).toBe('2'));
    expect(text(one('console-toggle'))).toContain(tr('en', 'status-console-unseen-errors', { count: 2 }));

    await fireEvent.click(one('console-toggle')!);
    await find('console-panel');
    await waitFor(() => expect(badge()).toBeNull());
    expect(one('console-toggle')!.getAttribute('aria-pressed')).toBe('true');
    // Seen while open: a failure the panel shows never counts.
    await send({ Failed: errorInfo('http.connect') });
    await settle(50);
    await fireEvent.click(one('console-toggle')!);
    await settle();
    expect(badge()).toBeNull();
  });

  it('counts warnings in orange; an unseen error takes over the badge', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    await send({ Completed: responseView({ warnings: [{ code: 'http.insecure', message: 'TLS not verified' }] }) });
    await waitFor(() => expect(badge()?.getAttribute('data-level')).toBe('warn'));
    expect(badge()!.classList.contains('warn')).toBe(true);
    expect(text(badge())).toBe('1');
    await send({ Failed: errorInfo('http.connect') });
    await waitFor(() => expect(badge()?.getAttribute('data-level')).toBe('err'));
    expect(text(badge())).toBe('1');
  });

  it('is translated in vi', () => {
    expect(tr('vi', 'status-console-unseen-warnings', { count: 3 })).toContain('3');
    expect(tr('vi', 'status-console-unseen-warnings', { count: 3 })).not.toBe(tr('en', 'status-console-unseen-warnings', { count: 3 }));
  });
});
