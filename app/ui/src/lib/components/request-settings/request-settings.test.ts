import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import type { SettingsExplain_Serialize, SettingsLevel } from '../../bindings';
import { formatNumber } from '../../i18n/format';
import { calls, mockCommands } from '../../../test/ipc-mock';
import RequestSettings from './RequestSettings.svelte';

const REQ = '01HXSETTR00000000000000R1';
const FOLDER = '01HXSETTF00000000000000F1';

function explain(
  over: { timeout?: [number, SettingsLevel]; verifyTls?: boolean } = {},
): SettingsExplain_Serialize {
  const [timeout, timeoutSource] = over.timeout ?? [5000, 'Workspace'];
  return {
    effective: {
      timeout_ms: timeout,
      follow_redirects: true,
      max_redirects: 10,
      verify_tls: over.verifyTls ?? false,
      proxy: null,
      client_cert: null,
      spill_bytes: 10485760,
    },
    sources: {
      timeout_ms: timeoutSource,
      follow_redirects: 'Default',
      max_redirects: 'Default',
      verify_tls: { Folder: FOLDER },
      proxy: 'Default',
      client_cert: 'Default',
      spill_bytes: 'Default',
    },
    levels: [
      ['Default', 'Default', {}],
      ['User', 'User', { timeout_ms: 30000 }],
      ['Workspace', 'Demo WS', { timeout_ms: 5000 }],
      [{ Folder: FOLDER }, 'Users', { verify_tls: false }],
      [{ Request: REQ }, 'List users', timeoutSource === 'Workspace' ? {} : { timeout_ms: timeout }],
    ],
  } as SettingsExplain_Serialize;
}

/** Everything a row shows: its text plus the state of its form controls. */
function shown(row: Element): string {
  const controls = [...row.querySelectorAll<HTMLInputElement | HTMLSelectElement>('input, select')].map((c) =>
    c instanceof HTMLInputElement && (c.type === 'checkbox' || c.type === 'radio') ? `[${c.checked}]` : `[${c.value}]`,
  );
  return `${row.textContent ?? ''} ${controls.join(' ')}`;
}

async function row(container: HTMLElement, field: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = container.querySelector<HTMLElement>(`[data-testid="setting-row"][data-field="${field}"]`);
    expect(el).not.toBeNull();
    return el!;
  });
}

function showsNumber(row: Element, n: number) {
  const text = shown(row);
  expect(text.includes(String(n)) || text.includes(formatNumber(n))).toBe(true);
}

afterEach(() => cleanup());

describe('request settings tab', () => {
  it('shows each inherited value with its source from settings_explain', async () => {
    mockCommands({ settings_explain: () => explain() });
    const { container } = render(RequestSettings, { id: REQ });

    const timeout = await row(container, 'timeout_ms');
    await waitFor(() => expect(timeout.dataset.source).toBe('workspace'));
    showsNumber(timeout, 5000);

    const maxRedirects = await row(container, 'max_redirects');
    expect(maxRedirects.dataset.source).toBe('default');
    showsNumber(maxRedirects, 10);

    expect((await row(container, 'follow_redirects')).dataset.source).toBe('default');
    expect((await row(container, 'verify_tls')).dataset.source).toBe('folder');

    expect(calls('settings_explain')).toContainEqual({ target: { Item: REQ } });
  });

  it('shows the boolean value, not just the source', async () => {
    mockCommands({ settings_explain: () => explain({ verifyTls: false }) });
    const off = render(RequestSettings, { id: REQ });
    const offRow = await row(off.container, 'verify_tls');
    await waitFor(() => expect(offRow.dataset.source).toBe('folder'));
    const offText = shown(offRow);
    cleanup();

    mockCommands({ settings_explain: () => explain({ verifyTls: true }) });
    const on = render(RequestSettings, { id: REQ });
    const onRow = await row(on.container, 'verify_tls');
    await waitFor(() => expect(onRow.dataset.source).toBe('folder'));
    expect(shown(onRow)).not.toBe(offText);
  });

  it('override and clear override go through settings_set_level on the request', async () => {
    let current = explain();
    mockCommands({
      settings_explain: () => current,
      settings_set_level: ({ settings }) => {
        current =
          typeof settings.timeout_ms === 'number'
            ? explain({ timeout: [settings.timeout_ms, { Request: REQ }] })
            : explain();
        return current;
      },
    });
    const { container } = render(RequestSettings, { id: REQ });
    const timeout = await row(container, 'timeout_ms');
    await waitFor(() => expect(timeout.dataset.source).toBe('workspace'));

    const toggle = () =>
      container.querySelector<HTMLElement>('[data-testid="setting-override"][data-field="timeout_ms"]')!;
    expect(toggle()).not.toBeNull();
    await fireEvent.click(toggle());

    await waitFor(() => expect(calls('settings_set_level').length).toBeGreaterThan(0));
    const set = calls('settings_set_level').at(-1) as any;
    expect(set.target).toEqual({ Item: REQ });
    expect(typeof set.settings.timeout_ms).toBe('number');
    await waitFor(async () => expect((await row(container, 'timeout_ms')).dataset.source).toBe('request'));

    const before = calls('settings_set_level').length;
    await fireEvent.click(toggle());

    await waitFor(() => expect(calls('settings_set_level').length).toBeGreaterThan(before));
    const clear = calls('settings_set_level').at(-1) as any;
    expect(clear.target).toEqual({ Item: REQ });
    expect(clear.settings.timeout_ms ?? null).toBeNull();
    await waitFor(async () => {
      const r = await row(container, 'timeout_ms');
      expect(r.dataset.source).toBe('workspace');
      showsNumber(r, 5000);
    });
  });
});
