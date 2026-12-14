// The Alert asking whether to trust a workspace's scripts.
//
// | Clause  | Tests |
// | AC-22.a | alertdialog titled with the workspace name, hint line, three answers; Enter = Trust, Esc = Don't Run |
// | AC-22.b | a Git workspace's body names Git and the census; parts that are zero are left out |
// | AC-22.c | a folder workspace's body does not mention Git |
// | AC-22.a | above the title: the app icon and a warning badge |
// | AC-24.b | trust.ftl / workspace.ftl / workspaces.ftl keys in en and vi, no em dash |
//
// Names follow the shared contract (TrustAlert props, sendWithTrust, trust-alert-* / workspace-trust-* testids,
// trust.ftl / workspace.ftl / workspaces.ftl keys) and testids already in the code (wss-row, ws-recent-item,
// welcome-recent-item with data-path).

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import type { Component } from 'svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { ScriptCensus, TrustOrigin, WorkspaceTrust } from '../../bindings';
import { t } from '../../i18n';

type Answer = 'trust' | 'deny' | 'review';
type Props = { trust: WorkspaceTrust; name: string; onanswer: (answer: Answer) => void };

const modules = import.meta.glob<{ default: Component<Props> }>('./TrustAlert.svelte');

const locales = import.meta.glob('../../../../../../locales/*/*.ftl', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** Source of `locales/<language>/<file>`, or '' when the file does not exist. */
function ftl(language: string, file: string): string {
  return Object.entries(locales).find(([path]) => path.endsWith(`/locales/${language}/${file}`))?.[1] ?? '';
}

const ids = (source: string) => [...source.matchAll(/^([A-Za-z][\w-]*)\s*=/gm)].map((m) => m[1]).sort();

/** New UI keys of the trust Alert and the trust marks, by file. */
const NEW_KEYS: Record<string, string[]> = {
  'trust.ftl': [
    'trust-title',
    'trust-body',
    'trust-hint',
    'trust-action-trust',
    'trust-action-deny',
    'trust-action-review',
    'trust-state-trusted',
    'trust-state-untrusted',
    'trust-explain',
    'trust-revoke',
    'trust-open',
  ],
  'workspace.ftl': ['workspace-not-trusted'],
  'workspaces.ftl': ['workspaces-untrusted-badge', 'workspaces-trust-group'],
};

const CENSUS: ScriptCensus = { total: 14, collection: true, folders: 1, requests: 11, commands: 0 };

function trust(origin: TrustOrigin = 'git', census: Partial<ScriptCensus> = {}): WorkspaceTrust {
  return { state: 'unknown', census: { ...CENSUS, ...census }, origin };
}

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();

async function mount(value: WorkspaceTrust = trust(), name = 'payments-api') {
  const load = modules['./TrustAlert.svelte'];
  if (!load) throw new Error('components/trust/TrustAlert.svelte does not exist');
  const answers: Answer[] = [];
  render((await load()).default, { trust: value, name, onanswer: (a: Answer) => void answers.push(a) });
  const alert = await waitFor(() => one('trust-alert') ?? Promise.reject(new Error('trust-alert not rendered')));
  return { alert, answers };
}

/** The element keys go to: the focused one inside the alert, else the alert. */
function keyTarget(alert: HTMLElement): HTMLElement {
  const active = document.activeElement as HTMLElement | null;
  return active && alert.contains(active) ? active : alert;
}

afterEach(() => cleanup());

describe('trust alert', () => {
  it('is an alertdialog titled with the workspace name', async () => {
    const { alert } = await mount();
    expect(alert.getAttribute('role') === 'alertdialog' || alert.closest('[role="alertdialog"]') !== null).toBe(true);
    expect(text(one('trust-alert-title', alert))).toBe('Do you trust the scripts in “payments-api”?');
    expect(text(one('trust-alert-title', alert))).toBe(t('trust-title', { name: 'payments-api' }));
  });

  it('shows the "Without trust" hint and answers Trust, Don\'t Run Scripts and Review Scripts', async () => {
    const { alert, answers } = await mount();
    expect(t('trust-hint')).toMatch(/^Without trust/);
    expect(text(alert)).toContain(t('trust-hint'));
    const buttons: [string, Answer, string][] = [
      ['trust-alert-trust', 'trust', 'trust-action-trust'],
      ['trust-alert-deny', 'deny', 'trust-action-deny'],
      ['trust-alert-review', 'review', 'trust-action-review'],
    ];
    for (const [id, answer, label] of buttons) {
      const button = one(id, alert);
      expect(button, id).not.toBeNull();
      expect(text(button)).toBe(t(label));
      await fireEvent.click(button!);
      expect(answers.at(-1)).toBe(answer);
    }
  });

  it('Enter answers Trust', async () => {
    const { alert, answers } = await mount();
    await fireEvent.keyDown(keyTarget(alert), { key: 'Enter' });
    expect(answers).toEqual(['trust']);
  });

  it("Escape answers Don't Run Scripts", async () => {
    const { alert, answers } = await mount();
    await fireEvent.keyDown(keyTarget(alert), { key: 'Escape' });
    expect(answers).toEqual(['deny']);
  });
});

describe('trust alert icon', () => {
  it('shows the app icon with a warning badge above the title', async () => {
    const { alert } = await mount();
    const title = one('trust-alert-title', alert)!;
    const before = (el: Element) => Boolean(el.compareDocumentPosition(title) & Node.DOCUMENT_POSITION_FOLLOWING);
    // Graphics in the header above the title: <img>, <svg> or a role="img" element (any artwork).
    const graphics = [...alert.querySelectorAll('img, svg, [role="img"]')].filter(before);
    // The app icon: the first graphic above the title.
    const appIcon = graphics[0];
    expect(appIcon, 'app icon').toBeTruthy();
    // The badge: a separate graphic, neither inside nor wrapping the icon, also above the title.
    const badges = graphics.filter((el) => el !== appIcon && !appIcon.contains(el) && !el.contains(appIcon));
    expect(badges.length, 'warning badge').toBeGreaterThan(0);
  });
});

describe('trust strings', () => {
  it('every new key exists in en and vi, and trust.ftl has the same keys in both', () => {
    for (const [file, keys] of Object.entries(NEW_KEYS)) {
      for (const language of ['en', 'vi']) {
        expect(ids(ftl(language, file)), `${language}/${file}`).toEqual(expect.arrayContaining(keys));
      }
    }
    expect(ids(ftl('vi', 'trust.ftl'))).toEqual(ids(ftl('en', 'trust.ftl')));
  });

  it('the trust strings use no em dash', () => {
    for (const file of Object.keys(NEW_KEYS)) {
      for (const language of ['en', 'vi']) expect(ftl(language, file), `${language}/${file}`).not.toContain('\u2014');
    }
  });
});

describe('trust alert body', () => {
  it('names Git and counts the scripts by where they live', async () => {
    const { alert } = await mount();
    expect(text(one('trust-alert-body', alert))).toContain(
      'This workspace came from Git and has 14 scripts (collection, 1 folder, 11 requests)',
    );
  });

  it('leaves out the parts that count zero', async () => {
    const noFolders = await mount(trust('git', { total: 12, folders: 0 }));
    const body = text(one('trust-alert-body', noFolders.alert));
    expect(body).toContain('12 scripts (collection, 11 requests)');
    expect(body).not.toMatch(/\d+\s+folders?\b/i);
    cleanup();
    const noCollection = await mount(trust('git', { total: 6, collection: false, folders: 2, requests: 4, commands: 0 }));
    const other = text(one('trust-alert-body', noCollection.alert));
    expect(other).toContain('6 scripts (2 folders, 4 requests)');
    expect(other).not.toContain('collection');
  });

  it('does not mention Git for a workspace opened from a folder', async () => {
    const { alert } = await mount(trust('folder'));
    const body = text(one('trust-alert-body', alert));
    expect(body).toContain('14 scripts (collection, 1 folder, 11 requests)');
    expect(body).not.toContain('Git');
  });
});
