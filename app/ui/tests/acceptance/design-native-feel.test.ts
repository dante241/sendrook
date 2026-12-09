// Native feel: chrome text is not selectable and keeps the arrow cursor; data
// (inputs, editor, response body, sent values, headers, cookies, error card details)
// stays selectable; resize handles keep their own cursors.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { baseRules, declValue, rulesFor, source, sourcesMatching } from './design-css';
import { ID, appInfo, boot, bootWorkspace, byTestId, errorInfo, one, responseView, reveal, showResponse, toast } from './harness';

const SELECTABLE = ['input', 'textarea', '[contenteditable]', '.cm-content', '[data-selectable]'];

function selectable(el: HTMLElement | null): boolean {
  return Boolean(el?.closest('[data-selectable]'));
}

describe('native feel', () => {
  it('chrome text is unselectable with the default cursor', () => {
    const body = rulesFor(baseRules(), 'body');
    expect(declValue(body, 'user-select')).toBe('none');
    expect(declValue(body, '-webkit-user-select')).toBe('none');
    expect(declValue(body, 'cursor')).toBe('default');
  });

  it('inputs, editors and marked data are selectable with a text cursor', () => {
    const rules = baseRules();
    for (const sel of SELECTABLE) {
      const own = rulesFor(rules, sel);
      expect(declValue(own, 'user-select'), sel).toBe('text');
      expect(declValue(own, '-webkit-user-select'), sel).toBe('text');
    }
    for (const sel of ['input', 'textarea', '.cm-content']) expect(declValue(rulesFor(rules, sel), 'cursor'), sel).toBe('text');
  });

  it('response body, headers, cookies and sent values are selectable', async () => {
    await bootWorkspace();
    await showResponse(
      ID.list,
      responseView({
        headers: [['Content-Type', 'application/json'], ['Set-Cookie', 'sid=1']],
        cookies: [{ name: 'sid', value: '1', domain: null, path: null, expires: null, max_age: null, secure: false, http_only: false, same_site: null }],
      }),
    );
    expect(selectable(await reveal('response-body'))).toBe(true);
    const header = await reveal('resp-headers-row');
    expect(selectable(header)).toBe(true);
    const cookie = await reveal('cookie-row');
    expect(selectable(cookie)).toBe(true);
    expect(selectable(await reveal('sent-url'))).toBe(true);
    const sentRows = byTestId('sent-header-row');
    expect(sentRows.length).toBeGreaterThan(0);
    for (const r of sentRows) expect(selectable(r)).toBe(true);
  });

  it('opened error card details are selectable', async () => {
    await boot({ info: appInfo({ settings_error: errorInfo('engine.settings_parse', { path: '/data/settings.json' }, 'bad settings') }) });
    const t = await toast('engine.settings_parse');
    await fireEvent.click(t.querySelector<HTMLElement>('[data-testid="error-card-details"]') ?? one('error-card-details')!);
    const message = () => Array.from(t.querySelectorAll<HTMLElement>('*')).find((el) => el.textContent?.trim() === 'bad settings') ?? null;
    await waitFor(() => expect(selectable(message())).toBe(true));
  });

  it('nothing in the UI uses the pointer cursor', () => {
    const files = [...sourcesMatching(/\.svelte$/), ['lib/styles/base.css', source('lib/styles/base.css')] as [string, string]];
    const hits = files.flatMap(([f, text]) =>
      text
        .split('\n')
        .map((line, i) => [line, i + 1] as const)
        .filter(([line]) => /cursor\s*:\s*pointer/.test(line))
        .map(([, n]) => `${f}:${n}`),
    );
    expect(hits).toEqual([]);
  });

  it('splitters keep resize cursors and the row handle keeps the grab cursor', () => {
    const split = source('lib/components/layout/SplitPane.svelte');
    expect(split).toMatch(/cursor\s*:\s*col-resize/);
    expect(split).toMatch(/cursor\s*:\s*row-resize/);
    const kv = sourcesMatching(/^lib\/components\/kv\/[^/]+\.svelte$/).map(([, t]) => t).join('\n');
    expect(kv).toMatch(/cursor\s*:\s*grab/);
  });
});
