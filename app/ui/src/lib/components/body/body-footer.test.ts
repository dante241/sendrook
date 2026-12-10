import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import type { Body_Serialize, SettingsExplain_Serialize, SettingsLevel, VariableContext } from '../../bindings';
import { t } from '../../i18n';
import { calls, mockCommands } from '../../../test/ipc-mock';
import RequestSettings from '../request-settings/RequestSettings.svelte';
import BodyEditor from './BodyEditor.svelte';

const REQ = '01HXFOOTR00000000000000R1';
const FOLDER = '01HXFOOTF00000000000000F1';

/**
 * What `vars_context` reports for a raw body `text`: the `defined` variables, and an undefined
 * warning on every `{{name}}` of the body that is not one of them.
 */
function context(defined: string[], text: string): VariableContext {
  const issues = [...text.matchAll(/\{\{(\w+)\}\}/g)]
    .filter((m) => !defined.includes(m[1]))
    .map((m) => ({
      field: { type: 'body' },
      start: m.index,
      end: m.index + m[0].length,
      diagnostic: { code: 'template.undefined', args: { name: m[1] }, message: `undefined ${m[1]}` },
    }));
  return {
    request_id: REQ,
    revision: 1,
    variables: defined.map((name) => ({ name, layer: 'global', value: 'v', prompt: false, secret: false })),
    requests: [],
    issues,
  } as VariableContext;
}

function world(body: Body_Serialize, defined: string[] = [], fileSize = 0) {
  const request = {
    id: REQ,
    name: 'Upload',
    method: 'POST',
    url: 'https://api.x/upload',
    params: [],
    path_params: [],
    headers: [],
    disabled_auto_headers: [],
    body,
    auth: { type: 'inherit' },
    settings: {},
  };
  mockCommands({
    request_get: () => ({ request, dirty: false, conflict: null }),
    request_edit: () => ({ request, dirty: true, conflict: null }),
    vars_context: () => context(defined, body.type === 'raw' ? body.text : ''),
    workspace_file_size: () => fileSize,
  });
}

function raw(text: string): Body_Serialize {
  return { type: 'raw', lang: 'json', text } as Body_Serialize;
}

async function find(container: HTMLElement, selector: string): Promise<HTMLElement> {
  return waitFor(() => {
    const el = container.querySelector<HTMLElement>(selector);
    expect(el).not.toBeNull();
    return el!;
  });
}

async function editorView(container: HTMLElement): Promise<EditorView> {
  const view = EditorView.findFromDOM(await find(container, '.cm-editor'));
  expect(view).not.toBeNull();
  return view!;
}

/** Text of an element plus the values of its form fields. */
function shown(el: Element): string {
  const values = [...el.querySelectorAll<HTMLInputElement | HTMLSelectElement>('input, select')].map((c) => c.value);
  return `${el.textContent ?? ''} ${values.join(' ')}`;
}

function escape(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

// Components are found by the markup the lib/ui kit renders for them: PopUp `.pop` around its
// select, Button link `.btn.link`, Table `table.tbl[data-table]`, Card `.box`, FormRow `.frow`.

afterEach(() => cleanup());

describe('body bar and footer', () => {
  it('body type is a pop-up and Beautify is a link button', async () => {
    world(raw('{"a":1}'));
    const { container } = render(BodyEditor, { id: REQ });
    const mode = await find(container, '[data-testid="body-mode"]');
    expect(mode.closest('.pop')).not.toBeNull();
    const format = await find(container, '[data-testid="body-format"]');
    expect(format.classList.contains('btn')).toBe(true);
    expect(format.classList.contains('link')).toBe(true);
    expect(format.textContent?.trim()).toBe('Beautify');
  });

  it('footer shows caret position, formatted size and the undefined variable count', async () => {
    const text = '{"t":"{{nope}}"}';
    world(raw(text));
    const { container } = render(BodyEditor, { id: REQ });
    const footer = await find(container, '[data-testid="body-footer"]');
    await waitFor(() => {
      // 16 bytes, written as a number by Intl.
      expect(footer.textContent).toMatch(new RegExp(`${escape(t('body-footer-pos', { line: 1, col: 1 }))} · 16\\b`));
      expect(footer.textContent).toContain(t('body-footer-undefined', { count: 1 }));
    });
  });

  it('counts each undefined variable of the body', async () => {
    world(raw('{"a":"{{one}}","b":"{{two}}","c":"{{known}}"}'), ['known']);
    const { container } = render(BodyEditor, { id: REQ });
    const footer = await find(container, '[data-testid="body-footer"]');
    await waitFor(() => expect(footer.textContent).toContain(t('body-footer-undefined', { count: 2 })));
  });

  it('footer follows the caret', async () => {
    world(raw('{\n  "a": 1\n}'));
    const { container } = render(BodyEditor, { id: REQ });
    const view = await editorView(container);
    const footer = await find(container, '[data-testid="body-footer"]');
    view.dispatch({ selection: { anchor: view.state.doc.line(2).from + 2 } });
    await waitFor(() => expect(footer.textContent).toContain(t('body-footer-pos', { line: 2, col: 3 })));
  });

  it('footer has no variable part when every variable is defined', async () => {
    world(raw('{"t":"{{baseUrl}}"}'), ['baseUrl']);
    const { container } = render(BodyEditor, { id: REQ });
    const footer = await find(container, '[data-testid="body-footer"]');
    await waitFor(() => expect(footer.textContent).toContain(t('body-footer-pos', { line: 1, col: 1 })));
    const sample = t('body-footer-undefined', { count: 7 });
    const pattern = new RegExp(escape(sample).replace('7', '\\d+'));
    expect(footer.textContent).not.toMatch(pattern);
  });
});

describe('multipart table', () => {
  it('lists parts in a table with key, type and value columns; a file value shows its size and MIME', async () => {
    world({
      type: 'multipart',
      parts: [
        { name: 'title', enabled: true, value: { type: 'text', value: 'hi' } },
        { name: 'upload', enabled: true, value: { type: 'file', path: 'data/a.png', content_type: 'image/png' } },
      ],
    } as Body_Serialize, [], 2048);
    const { container } = render(BodyEditor, { id: REQ });
    const table = await find(container, 'table.tbl[data-table]');
    const head = table.querySelector('thead')!;
    expect(head.querySelectorAll('th').length).toBeGreaterThanOrEqual(4);
    for (const label of ['Key', 'Type', 'Value']) expect(head.textContent).toContain(label);

    const rows = [...table.querySelectorAll('tbody tr')];
    const text = rows.find((r) => shown(r).includes('title'))!;
    const file = rows.find((r) => shown(r).includes('upload'))!;
    expect(shown(text)).toContain('hi');
    expect(shown(text)).toMatch(/text/i);
    expect(shown(file)).toMatch(/file/i);
    expect(shown(file)).toContain('a.png');
    expect(shown(file)).toContain('image/png');
    // 2048 bytes: a number with a unit (2 KB), whatever the exact wording.
    await waitFor(() => expect(shown(file)).toMatch(/\b2(\.0)?\s*[A-Za-z]+/));
  });
});

function explain(timeout: [number, SettingsLevel] = [5000, 'Workspace']): SettingsExplain_Serialize {
  const [value, source] = timeout;
  return {
    effective: {
      timeout_ms: value,
      follow_redirects: true,
      max_redirects: 10,
      verify_tls: false,
      proxy: null,
      client_cert: null,
      spill_bytes: 10485760,
    },
    sources: {
      timeout_ms: source,
      follow_redirects: 'Default',
      max_redirects: 'Default',
      verify_tls: { Folder: FOLDER },
      proxy: 'Default',
      client_cert: 'Default',
      spill_bytes: 'Default',
    },
    levels: [
      ['Default', 'Default', {}],
      ['Workspace', 'Demo WS', { timeout_ms: 5000 }],
      [{ Folder: FOLDER }, 'Users', { verify_tls: false }],
      [{ Request: REQ }, 'Upload', source === 'Workspace' ? {} : { timeout_ms: value }],
    ],
  } as SettingsExplain_Serialize;
}

/** The card row (FormRow inside a Card) whose label reads `label`. */
function settingRow(container: HTMLElement, label: RegExp): HTMLElement | undefined {
  return [...container.querySelectorAll<HTMLElement>('.box .frow')].find((r) => label.test(r.textContent ?? ''));
}

function button(row: HTMLElement, label: RegExp): HTMLElement | undefined {
  return [...row.querySelectorAll<HTMLElement>('button')].find((b) => label.test(b.textContent ?? ''));
}

describe('request settings cards', () => {
  it('each setting is a form row in a card showing its source', async () => {
    mockCommands({ settings_explain: () => explain() });
    const { container } = render(RequestSettings, { id: REQ });
    for (const label of [/timeout/i, /redirect/i, /verify/i, /proxy/i, /client cert/i]) {
      await waitFor(() => expect(settingRow(container, label), String(label)).toBeDefined());
    }
    expect(settingRow(container, /timeout/i)!.textContent).toContain(t('body-settings-source-workspace'));
    expect(settingRow(container, /verify/i)!.textContent).toContain(t('body-settings-source-folder', { name: 'Users' }));
  });

  it('Override sets the value on the request and Reset clears it, through settings_set_level', async () => {
    let current = explain();
    mockCommands({
      settings_explain: () => current,
      settings_set_level: ({ settings }) => {
        current =
          typeof settings.timeout_ms === 'number' ? explain([settings.timeout_ms, { Request: REQ }]) : explain();
        return current;
      },
    });
    const { container } = render(RequestSettings, { id: REQ });
    const row = () => settingRow(container, /timeout/i)!;
    const override = await waitFor(() => {
      const b = button(row(), /override/i);
      expect(b).toBeDefined();
      return b!;
    });
    await fireEvent.click(override);
    await waitFor(() => expect(calls('settings_set_level').length).toBeGreaterThan(0));

    await waitFor(() => expect(row().textContent).toContain(t('body-settings-source-request')));
    expect(row().classList.contains('hl')).toBe(true);
    const reset = await waitFor(() => {
      const b = button(row(), /reset/i);
      expect(b).toBeDefined();
      return b!;
    });
    const before = calls('settings_set_level').length;
    await fireEvent.click(reset);
    await waitFor(() => expect(calls('settings_set_level').length).toBeGreaterThan(before));
    await waitFor(() => expect(row().textContent).toContain(t('body-settings-source-workspace')));
    expect(row().classList.contains('hl')).toBe(false);
  });
});
