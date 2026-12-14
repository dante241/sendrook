// Trust marks of workspaces: `· not trusted` after the path in the switcher and on Welcome (trust per
// root from `workspace_trust_roots`), and in Workspace Settings an `Untrusted` row badge plus a Trust
// group whose Trust… / Revoke Trust acts on the open workspace only. Marks follow a trust change.
//
// | Clause  | Tests |
// | AC-23.a | switcher marks untrusted recent workspaces from workspace_trust_roots |
// | AC-23.b | Welcome marks untrusted recent workspaces |
// | AC-23.c | Workspace Settings: Untrusted badge, "Not trusted" group, Trust… opens the trust Alert |
// | AC-23.d | trusted open workspace: "Trusted" group, Revoke Trust sends decision revoke |
// | AC-23.e | switcher, Welcome and Workspace Settings follow a trust change without reopening |
// | AC-23 edges | a newly created workspace: no suffix, Revoke Trust; a symlinked recent path to a trusted root: no suffix |
//
// Names follow the shared contract (TrustAlert props, sendWithTrust, trust-alert-* / workspace-trust-* testids,
// trust.ftl / workspace.ftl / workspaces.ftl keys) and testids already in the code (wss-row, ws-recent-item,
// welcome-recent-item with data-path).

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../../test/ipc-mock';
import { t } from '../../i18n';
import type { CommandName } from '../../ipc';
import { settings } from '../../stores/settings';
import { workspace } from '../../stores/workspace';
import WorkspacesWindow from '../../../WorkspacesWindow.svelte';
import Welcome from './Welcome.svelte';
import WorkspaceSwitcher from './WorkspaceSwitcher.svelte';

vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));

const SHOP = '/Users/demo/Projects/storefront';
const PAY = '/Users/demo/Work/payments-api';
/** A recent path that is a symlink to SHOP: the engine compares canonical roots (it is trusted with SHOP). */
const LINK = '/Users/demo/shop-link';
const CANONICAL: Record<string, string> = { [LINK]: SHOP };

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

/** An engine where `trusted` roots are trusted (compared canonically); `workspace_trust_set` acts on the open
 *  workspace and announces the new settings. */
function world(trusted: Set<string>, extra: Handlers = {}, paths = [SHOP, PAY], open = SHOP): Handlers {
  let revision = 1;
  const userSettings = () => ({
    show_welcome: true,
    recent_workspaces: paths,
    trusted_workspaces: [...trusted].map((root) => ({ id: '01HXTRUSTW000000000000000W', root, trusted_unix_ms: 1 })),
  });
  const census = { total: 3, collection: true, folders: 0, requests: 2, commands: 0 };
  return {
    workspace_open: (a) => ({ tree: { root: a.path, name: 'storefront', read_only: false, nodes: [] }, warnings: [] }),
    workspace_recent: () => paths,
    workspaces_list: () =>
      paths.map((path) => ({ path, name: path.split('/').at(-1), missing: false, open: path === open })),
    workspaces_info: (a) => ({
      path: a.path,
      name: a.path.split('/').at(-1),
      format_version: 5,
      request_count: 1,
      environments: [],
      default_env: null,
      settings: { timeout_ms: 30000, follow_redirects: true, verify_tls: true },
      open: a.path === open,
    }),
    workspace_trust_roots: (a) => (a.roots as string[]).map((r) => trusted.has(CANONICAL[r] ?? r)),
    workspace_trust_get: () => ({ state: trusted.has(open) ? 'trusted' : 'unknown', census, origin: 'git' }),
    workspace_trust_set: (a) => {
      if (a.decision === 'trust') trusted.add(open);
      if (a.decision === 'revoke') trusted.delete(open);
      revision += 1;
      void emitEvent('settings://changed', { settings: userSettings(), revision });
      return { state: trusted.has(open) ? 'trusted' : 'unknown', census, origin: 'git' };
    },
    settings_get: () => ({ settings: userSettings(), revision }),
    app_info: () => ({ version: '1.2.3', system_locale: null, settings_error: null, platform: 'macos' }),
    'plugin:window|show': () => null,
    git_available: () => true,
    workspace_dirty: () => [],
    workspace_local_get: () => ({ tabs: [], focused_pane: 'primary' }),
    workspace_local_set: () => null,
    ...extra,
  } as Handlers;
}

/** Announces that `root` was trusted elsewhere (another window wrote the settings). */
async function trustedElsewhere(trusted: Set<string>, root: string) {
  trusted.add(root);
  const roots = [...trusted].map((r) => ({ id: '01HXTRUSTW000000000000000W', root: r, trusted_unix_ms: 2 }));
  await emitEvent('settings://changed', {
    settings: { show_welcome: true, recent_workspaces: [SHOP, PAY], trusted_workspaces: roots },
    revision: 99,
  });
}

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

async function find(id: string, root: ParentNode = document): Promise<HTMLElement> {
  return waitFor(() => one(id, root) ?? Promise.reject(new Error(`${id} not rendered`)));
}

const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const item = (testid: string, path: string) =>
  document.querySelector<HTMLElement>(`[data-testid="${testid}"][data-path="${path}"]`);
const label = (el: HTMLElement | null) => (el ? one('workspace-trust-label', el) : null);
const row = (path: string) => item('wss-row', path);

afterEach(() => {
  cleanup();
  workspace.reset();
  settings.reset();
  window.history.replaceState(null, '', '/');
});

describe('switcher and Welcome', () => {
  it('the switcher writes "· not trusted" after untrusted workspaces only, asking the engine per root', async () => {
    const trusted = new Set([SHOP]);
    mockCommands(world(trusted));
    await settings.load(null);
    await workspace.open(SHOP);
    render(WorkspaceSwitcher);
    await fireEvent.click(await find('ws-button'));
    await waitFor(() => expect(text(label(item('ws-recent-item', PAY)))).toBe(t('workspace-not-trusted')));
    expect(t('workspace-not-trusted')).toContain('not trusted');
    expect(label(item('ws-recent-item', SHOP))).toBeNull();
    const asked = calls('workspace_trust_roots').at(-1) as { roots: string[] };
    expect(asked.roots).toEqual(expect.arrayContaining([SHOP, PAY]));
  });

  it('Welcome marks untrusted recent workspaces and drops the mark once one is trusted', async () => {
    const trusted = new Set([SHOP]);
    mockCommands(world(trusted));
    await settings.load(null);
    render(Welcome);
    await waitFor(() => expect(text(label(item('welcome-recent-item', PAY)))).toBe(t('workspace-not-trusted')));
    expect(label(item('welcome-recent-item', SHOP))).toBeNull();
    const page = one('welcome');
    await trustedElsewhere(trusted, PAY);
    await waitFor(() => expect(label(item('welcome-recent-item', PAY))).toBeNull());
    expect(one('welcome')).toBe(page);
  });

  it('a recent path that is a symlink to a trusted root has no suffix', async () => {
    mockCommands(world(new Set([SHOP]), {}, [LINK, PAY]));
    await settings.load(null);
    render(Welcome);
    await waitFor(() => expect(label(item('welcome-recent-item', PAY))).not.toBeNull());
    expect(label(item('welcome-recent-item', LINK))).toBeNull();
  });

  it('a newly created workspace has no suffix and offers Revoke Trust', async () => {
    const trusted = new Set<string>();
    const fresh = '/Users/demo/Projects/fresh-api';
    const created: Handlers = {
      workspace_create: (a) => {
        trusted.add(`${a.parent}/${a.name}`);
        return { tree: { root: `${a.parent}/${a.name}`, name: a.name, read_only: false, nodes: [] }, warnings: [] };
      },
    };
    mockCommands(world(trusted, created, [fresh, PAY], fresh));
    await settings.load(null);
    await workspace.create('/Users/demo/Projects', 'fresh-api', 'Empty', false, false);
    render(WorkspaceSwitcher);
    await fireEvent.click(await find('ws-button'));
    await waitFor(() => expect(label(item('ws-recent-item', PAY))).not.toBeNull());
    expect(label(item('ws-recent-item', fresh))).toBeNull();
    cleanup();
    mockCommands(world(trusted, created, [fresh, PAY], fresh));
    render(WorkspacesWindow);
    await fireEvent.click(await waitFor(() => row(fresh) ?? Promise.reject(new Error('fresh row not rendered'))));
    const group = await find('workspace-trust-group');
    await waitFor(() => expect(text(one('workspace-trust-action', group))).toBe(t('trust-revoke')));
    expect(one('workspace-trust-badge', row(fresh)!)).toBeNull();
  });

  it('the switcher follows a trust change while open', async () => {
    const trusted = new Set<string>();
    mockCommands(world(trusted));
    await settings.load(null);
    await workspace.open(SHOP);
    render(WorkspaceSwitcher);
    await fireEvent.click(await find('ws-button'));
    await waitFor(() => expect(label(item('ws-recent-item', PAY))).not.toBeNull());
    await trustedElsewhere(trusted, PAY);
    await waitFor(() => expect(label(item('ws-recent-item', PAY))).toBeNull());
  });
});

describe('Workspace Settings', () => {
  async function open(path: string, trusted: Set<string>) {
    mockCommands(world(trusted));
    window.history.replaceState(null, '', `/?view=workspaces&path=${encodeURIComponent(path)}`);
    render(WorkspacesWindow);
    await waitFor(() => expect(row(SHOP)).not.toBeNull());
    return find('workspace-trust-group');
  }

  it('an untrusted open workspace: Untrusted badge, "Not trusted" group, Trust… opens the trust Alert', async () => {
    const group = await open(SHOP, new Set());
    await waitFor(() => expect(text(one('workspace-trust-badge', row(SHOP)!))).toBe(t('workspaces-untrusted-badge')));
    expect(t('workspaces-untrusted-badge')).toBe('Untrusted');
    await waitFor(() => expect(text(group)).toContain(t('trust-state-untrusted')));
    expect(text(group)).toContain(t('trust-explain'));
    const action = await find('workspace-trust-action', group);
    expect(text(action)).toBe(t('trust-open'));
    await fireEvent.click(action);
    await find('trust-alert');
  });

  it('a trusted open workspace: "Trusted" group and Revoke Trust sends revoke, then every mark follows', async () => {
    const group = await open(SHOP, new Set([SHOP]));
    await waitFor(() => expect(text(group)).toContain(t('trust-state-trusted')));
    expect(one('workspace-trust-badge', row(SHOP)!)).toBeNull();
    const action = await find('workspace-trust-action', group);
    expect(text(action)).toBe(t('trust-revoke'));
    await fireEvent.click(action);
    await waitFor(() => expect(calls('workspace_trust_set')).toHaveLength(1));
    expect((calls('workspace_trust_set')[0] as { decision: string }).decision).toBe('revoke');
    await waitFor(() => expect(text(one('workspace-trust-group'))).toContain(t('trust-state-untrusted')));
    await waitFor(() => expect(one('workspace-trust-badge', row(SHOP)!)).not.toBeNull());
    expect(text(one('workspace-trust-action'))).toBe(t('trust-open'));
  });

  it('a workspace that is not open shows its status but offers no Trust… or Revoke Trust', async () => {
    const group = await open(PAY, new Set([SHOP]));
    await waitFor(() => expect(text(one('workspace-trust-badge', row(PAY)!))).toBe(t('workspaces-untrusted-badge')));
    await waitFor(() => expect(text(group)).toContain(t('trust-state-untrusted')));
    const action = one('workspace-trust-action', group) as HTMLButtonElement | null;
    expect(action === null || action.disabled || action.getAttribute('aria-disabled') === 'true').toBe(true);
  });
});
