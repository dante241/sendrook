// The variables peek of the status bar: the eye button after the environment pop-up opens the active
// environment's variables and the globals; a plain value is edited in place (one env_save with only that
// value changed), a secret value never reaches the DOM, Escape closes and gives the focus back.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { EnvironmentSnapshot } from '../../bindings';
import { setLang } from '../../i18n';
import { env } from '../../stores/env';
import { calls, mockCommands } from '../../../test/ipc-mock';
import StatusBar from '../layout/StatusBar.svelte';

type Json = any;

const DEV = '01HXENVPEEK00000000000000E1';
const SECRET = 'sk-live-hidden-value';

function snapshot(): EnvironmentSnapshot {
  return {
    environments: [
      {
        id: DEV,
        name: 'dev',
        color: 'green',
        variables: [
          { key: 'base', value: 'https://dev', enabled: true },
          { key: 'token', value: '', enabled: true, secret: true },
          { key: 'old', value: 'x', enabled: false },
        ],
      },
    ],
    globals: [{ key: 'host', value: 'api.x', enabled: true }],
    active: DEV,
    revision: 4,
  } as EnvironmentSnapshot;
}

let world: EnvironmentSnapshot;

beforeEach(async () => {
  setLang('en');
  world = snapshot();
  mockCommands({
    env_list: () => world,
    env_save: (a: Json) => {
      world = { ...world, environments: [a.environment], revision: world.revision + 1 } as EnvironmentSnapshot;
      return world;
    },
    globals_set: (a: Json) => (world = { ...world, globals: a.variables, revision: world.revision + 1 } as EnvironmentSnapshot),
  });
  await env.load();
  render(StatusBar);
});

afterEach(() => cleanup());

const q = (id: string, root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));

async function openPeek(): Promise<{ button: HTMLButtonElement; peek: HTMLElement }> {
  const button = (await waitFor(() => q('env-peek-button')[0] ?? Promise.reject(new Error('no button')))) as HTMLButtonElement;
  expect(button.getAttribute('aria-label')).toBe('Show variables');
  await waitFor(() => expect(button.disabled).toBe(false));
  await fireEvent.click(button);
  const peek = await waitFor(() => q('env-peek')[0] ?? Promise.reject(new Error('no peek')));
  return { button, peek };
}

const valueOf = (peek: HTMLElement, scope: string, key: string) =>
  q(`env-peek-${scope}`, peek)[0]
    .querySelector<HTMLElement>(`[data-key="${key}"]`)!
    .querySelector<HTMLInputElement>('[data-testid="env-peek-value"]');

describe('variables peek', () => {
  it('the eye button opens the active environment and the globals', async () => {
    const { button, peek } = await openPeek();
    expect(button.getAttribute('aria-expanded')).toBe('true');
    expect(q('env-peek-name', peek)[0].textContent?.trim()).toBe('dev');
    const keys = (scope: string) => q('env-peek-row', q(`env-peek-${scope}`, peek)[0]).map((r) => r.dataset.key);
    expect(keys('env')).toEqual(['base', 'token', 'old']);
    expect(keys('globals')).toEqual(['host']);
    expect(valueOf(peek, 'env', 'base')!.value).toBe('https://dev');
    expect(valueOf(peek, 'globals', 'host')!.value).toBe('api.x');
  });

  it('Enter saves the environment once with only that value changed', async () => {
    const { peek } = await openPeek();
    const base = valueOf(peek, 'env', 'base')!;
    base.focus();
    await fireEvent.input(base, { target: { value: 'https://dev2' } });
    await fireEvent.keyDown(base, { key: 'Enter' });
    await fireEvent.blur(base);
    await waitFor(() => expect(calls('env_save')).toHaveLength(1));
    await new Promise((r) => setTimeout(r, 30));
    expect(calls('env_save')).toHaveLength(1);
    const sent = (calls('env_save')[0] as Json).environment;
    expect(sent.variables).toEqual([
      { key: 'base', value: 'https://dev2', enabled: true },
      { key: 'token', value: '', enabled: true, secret: true },
      { key: 'old', value: 'x', enabled: false },
    ]);
    expect(calls('globals_set')).toHaveLength(0);
  });

  it('Escape in a changed field puts the value back without saving', async () => {
    const { peek } = await openPeek();
    const host = valueOf(peek, 'globals', 'host')!;
    host.focus();
    await fireEvent.input(host, { target: { value: 'api.y' } });
    await fireEvent.keyDown(host, { key: 'Escape' });
    await waitFor(() => expect(host.value).toBe('api.x'));
    expect(q('env-peek').length).toBe(1);
    await fireEvent.blur(host);
    expect(calls('globals_set')).toHaveLength(0);
  });

  it('a secret row is read-only and its value never reaches the DOM', async () => {
    world = {
      ...world,
      environments: [{ ...world.environments[0], variables: [{ key: 'token', value: SECRET, secret: true }] }],
    } as EnvironmentSnapshot;
    await env.load();
    const { peek } = await openPeek();
    const row = peek.querySelector<HTMLElement>('[data-key="token"]')!;
    expect(row.querySelector('input')).toBeNull();
    expect(q('env-peek-secret', row)[0].textContent?.trim()).toBe('Secret');
    expect(document.body.innerHTML).not.toContain(SECRET);
  });

  it('Escape closes the peek and gives the focus back to the eye button', async () => {
    const { button, peek } = await openPeek();
    await fireEvent.keyDown(valueOf(peek, 'env', 'base')!, { key: 'Escape' });
    await waitFor(() => expect(q('env-peek')).toHaveLength(0));
    expect(document.activeElement).toBe(button);
    expect(button.getAttribute('aria-expanded')).toBe('false');
  });

  it('past 8 rows a filter narrows them by name or value', async () => {
    world = {
      ...world,
      globals: Array.from({ length: 8 }, (_, i) => ({ key: `g${i}`, value: i === 5 ? 'needle' : 'v', enabled: true })),
    } as EnvironmentSnapshot;
    await env.load();
    const { peek } = await openPeek();
    const filter = q('env-peek-filter', peek)[0] as HTMLInputElement;
    expect(document.activeElement).toBe(filter);
    await fireEvent.input(filter, { target: { value: 'need' } });
    await waitFor(() => expect(q('env-peek-row', peek).map((r) => r.dataset.key)).toEqual(['g5']));
  });

  it('with few rows there is no filter', async () => {
    const { peek } = await openPeek();
    expect(q('env-peek-filter', peek)).toHaveLength(0);
  });

  it('a press outside closes it', async () => {
    await openPeek();
    await fireEvent.pointerDown(document.body);
    await waitFor(() => expect(q('env-peek')).toHaveLength(0));
  });

  it('a value field offers the {{ suggestions with the globals', async () => {
    const { peek } = await openPeek();
    const base = valueOf(peek, 'env', 'base')!;
    base.focus();
    await fireEvent.focus(base);
    base.value = '{{h';
    base.setSelectionRange(3, 3);
    await fireEvent.input(base);
    const items = await waitFor(() => {
      const found = q('template-suggest-item').map((i) => i.textContent ?? '');
      if (found.length === 0) throw new Error('no suggestions');
      return found;
    });
    expect(items.some((s) => s.includes('host'))).toBe(true);
  });
});
