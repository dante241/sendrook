// URL row and section tab row of the request editor: method pop-up with Custom…, URL field with
// variable chips, Save / Send, one row of section tabs with counts, Cookies link and snippet button.

import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { KeyValue_Serialize, RequestEdit_Deserialize, Request_Serialize, VariableContext } from '../../bindings';
import { defineCommands, type CommandId } from '../../commands';
import { setLang } from '../../i18n';
import type { CommandName } from '../../ipc';
import { bindingLabel, effectiveBindings } from '../../shortcuts';
import { responses } from '../../stores/responses';
import { tabs } from '../../stores/tabs';
import RequestEditor from './RequestEditor.svelte';

vi.mock('../body/BodyEditor.svelte', () => ({ default: () => {} }));
vi.mock('../request-settings/RequestSettings.svelte', () => ({ default: () => {} }));

const REQ = '01HXURLROW0000000000000R1';
const STANDARD = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'];
const SECTIONS = ['params', 'auth', 'headers', 'body', 'scripts', 'settings', 'docs', 'examples'];

const CTX: VariableContext = {
  request_id: REQ,
  revision: 1,
  variables: [{ name: 'known', layer: 'global', value: 'K', prompt: false, secret: false }],
  requests: [],
  issues: [],
};

type Handlers = Partial<Record<CommandName, (args: any) => unknown>>;

function request(patch: Partial<Request_Serialize> = {}): Request_Serialize {
  return {
    id: REQ,
    name: 'List users',
    method: 'GET',
    url: 'https://api.x/users',
    params: [{ key: 'page', value: '1' }],
    path_params: [],
    headers: [],
    ...patch,
  };
}

/** The engine: loads a clean draft; every edit applies Method / Url and returns a dirty draft. */
function engine(initial: Request_Serialize, extra: Handlers = {}): Handlers {
  let current = structuredClone(initial);
  return {
    request_get: () => ({ request: structuredClone(current), dirty: false, conflict: null }),
    request_edit: ({ edit }: { edit: RequestEdit_Deserialize }) => {
      if ('Method' in edit && edit.Method !== undefined) current = { ...current, method: edit.Method };
      if ('Url' in edit && edit.Url !== undefined) current = { ...current, url: edit.Url, params: [] as KeyValue_Serialize[] };
      return { request: structuredClone(current), dirty: true, conflict: null };
    },
    request_auto_headers: () => [],
    request_inherited_headers: () => [],
    request_inherited_auth: () => ({ auth: { type: 'none' }, owner: null }),
    vars_context: () => CTX,
    ...extra,
  };
}

async function mount(initial: Request_Serialize, extra: Handlers = {}) {
  cleanup();
  responses.reset();
  mockCommands(engine(initial, extra));
  tabs.restore([], null);
  tabs.openPinned(REQ);
  render(RequestEditor, { id: REQ });
  await waitFor(() => expect(one('url-input')).not.toBeNull());
  await waitFor(() => expect(one('request-tabs')).not.toBeNull());
}

function one(id: string, root: ParentNode = document): HTMLElement | null {
  return root.querySelector<HTMLElement>(`[data-testid="${id}"]`);
}

function must(id: string, root: ParentNode = document): HTMLElement {
  const el = one(id, root);
  if (!el) throw new Error(`${id} not rendered`);
  return el;
}

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
}

/** The button of the method pop-up (a select-only combobox). */
function methodSelect(): HTMLElement {
  return must('method-select');
}

/** The options of the open method list, opening it first. */
async function methodOptions(): Promise<HTMLElement[]> {
  const button = methodSelect();
  if (button.getAttribute('aria-expanded') !== 'true') await fireEvent.click(button);
  return Array.from(must('method-select-menu').querySelectorAll<HTMLElement>('[role="option"]'));
}

const valueOf = (option: HTMLElement) => option.dataset.testid!.replace('method-select-option-', '');

function customInput(): HTMLInputElement {
  const el = must('method-custom');
  const input = el instanceof HTMLInputElement ? el : el.querySelector('input');
  if (!input) throw new Error('method-custom has no input');
  return input;
}

async function choose(button: HTMLElement, value: string) {
  if (button.getAttribute('aria-expanded') !== 'true') await fireEvent.click(button);
  await fireEvent.click(must(`method-select-option-${value}`));
}

async function commit(input: HTMLInputElement, value: string) {
  input.focus();
  await fireEvent.input(input, { target: { value } });
  await fireEvent.change(input, { target: { value } });
  await fireEvent.keyDown(input, { key: 'Enter' });
  input.blur();
  await fireEvent.blur(input);
}

function methodEdits(): string[] {
  return calls('request_edit')
    .map((a) => (a as { edit: RequestEdit_Deserialize }).edit)
    .flatMap((e) => ('Method' in e && e.Method !== undefined ? [e.Method] : []));
}

beforeEach(() => setLang('en'));
afterEach(() => {
  cleanup();
  responses.reset();
});

describe('method pop-up', () => {
  it('ac18_a_method_popup_lists_standard_methods_and_custom', async () => {
    await mount(request());
    const select = methodSelect();
    await waitFor(() => expect(select.dataset.value).toBe('GET'));
    const options = await methodOptions();
    expect(options.map(valueOf)).toEqual([...STANDARD, '__custom__']);
    expect(text(options.at(-1)!)).toBe('Custom…');
    // Each method in its colour (DELETE as m-del), the current one checked.
    expect(options.find((o) => valueOf(o) === 'DELETE')?.classList.contains('m-del')).toBe(true);
    expect(options.filter((o) => o.querySelector('.mck svg')).map(valueOf)).toEqual(['GET']);
    expect(one('method-custom')).toBeNull();

    await choose(select, '__custom__');
    await waitFor(() => expect(one('method-custom')).not.toBeNull());
    await commit(customInput(), 'PURGE');
    await waitFor(() => expect(methodEdits()).toContain('PURGE'));
  });

  it('ac18_a_standard_method_choice_edits_the_method', async () => {
    await mount(request());
    await choose(methodSelect(), 'POST');
    await waitFor(() => expect(methodEdits()).toEqual(['POST']));
  });

  it('ac18_b_unknown_method_shown_as_temporary_option_and_custom_field_kept', async () => {
    await mount(request({ method: 'PURGE' }));
    const select = methodSelect();
    await waitFor(() => expect(select.dataset.value).toBe('PURGE'));
    expect(text(select)).toBe('PURGE');
    expect(customInput().value).toBe('PURGE');

    await choose(select, 'GET');
    await waitFor(() => expect(methodEdits()).toEqual(['GET']));
    await waitFor(() => expect(one('method-custom')).toBeNull());
    await choose(methodSelect(), '__custom__');
    await waitFor(() => expect(customInput().value).toBe('PURGE'));
  });

  it('works from the keyboard: opens on the current method, type-ahead, Enter picks, Escape closes, focus stays', async () => {
    await mount(request());
    const button = methodSelect();
    await waitFor(() => expect(button.dataset.value).toBe('GET'));
    button.focus();
    const active = () => document.getElementById(button.getAttribute('aria-activedescendant') ?? '');

    await fireEvent.keyDown(button, { key: 'ArrowDown' });
    expect(button.getAttribute('aria-expanded')).toBe('true');
    expect(valueOf(active()!)).toBe('GET');
    await fireEvent.keyDown(button, { key: 'ArrowUp' });
    expect(valueOf(active()!)).toBe('__custom__');
    await fireEvent.keyDown(button, { key: 'Home' });
    expect(valueOf(active()!)).toBe('GET');
    await fireEvent.keyDown(button, { key: 'Escape' });
    expect(button.getAttribute('aria-expanded')).toBe('false');
    expect(one('method-select-menu')).toBeNull();
    expect(methodEdits()).toEqual([]);

    await fireEvent.keyDown(button, { key: 'Enter' });
    await fireEvent.keyDown(button, { key: 'd' });
    expect(valueOf(active()!)).toBe('DELETE');
    await fireEvent.keyDown(button, { key: 'Enter' });
    await waitFor(() => expect(methodEdits()).toEqual(['DELETE']));
    expect(one('method-select-menu')).toBeNull();
    expect(document.activeElement).toBe(button);
    // The face shows the badge label, the full name in the tooltip.
    await waitFor(() => expect(text(button)).toBe('DEL'));
    expect(button.title).toBe('DELETE');
  });
});

describe('URL field', () => {
  it('ac18_c_url_field_large_with_variable_chips', async () => {
    await mount(request({ url: '{{known}}/users/{{nope}}', params: [] }));
    const url = must('url-input');
    const field = url.closest('.fld.lg');
    expect(field).not.toBeNull();
    await waitFor(() => expect(one('template-overlay', field!)).not.toBeNull());
    await waitFor(() => {
      const chips = Array.from(field!.querySelectorAll('.var'));
      const known = chips.find((c) => text(c).includes('known'));
      const nope = chips.find((c) => text(c).includes('nope'));
      expect(known).toBeDefined();
      expect(nope).toBeDefined();
      expect(known!.classList.contains('bad')).toBe(false);
      expect(nope!.classList.contains('bad')).toBe(true);
    });
  });
});

describe('Save and Send', () => {
  it('ac18_d_save_shows_shortcut_disabled_until_dirty_and_runs_save', async () => {
    const save = vi.fn();
    defineCommands({ save: { run: save } });
    await mount(request());
    const button = must('save-button');
    expect(text(button)).toContain(bindingLabel(effectiveBindings({}).get('save')![0]));
    expect(button.hasAttribute('disabled')).toBe(true);

    await commit(must('url-input') as HTMLInputElement, 'https://api.x/changed');
    await waitFor(() => expect(must('save-button').hasAttribute('disabled')).toBe(false));
    await fireEvent.click(must('save-button'));
    await waitFor(() => expect(save).toHaveBeenCalledTimes(1));
  });

  it('ac18_d_send_runs_send_and_turns_into_cancel_running_cancel_while_sending', async () => {
    let tab = '';
    const send = vi.fn(() => responses.send(tab, REQ));
    const cancel = vi.fn();
    defineCommands({ send: { run: send }, cancel: { run: cancel } });
    await mount(request(), { request_send: () => null });
    tab = get(tabs).items.find((t) => t.requestId === REQ)!.id;
    expect(text(must('send-button'))).toContain('Send');

    await fireEvent.click(must('send-button'));
    await waitFor(() => expect(send).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(text(must('send-button'))).toContain('Cancel'));
    await fireEvent.click(must('send-button'));
    await waitFor(() => expect(cancel).toHaveBeenCalledTimes(1));
    expect(send).toHaveBeenCalledTimes(1);
  });
});

describe('section tabs', () => {
  it('ac18_e_section_tabs_order_without_counts', async () => {
    await mount(request());
    const bar = must('request-tabs');
    expect(bar.querySelectorAll('[role="tablist"]')).toHaveLength(1);
    const ids = Array.from(bar.querySelectorAll('[role="tab"]')).map((e) => e.getAttribute('data-testid'));
    expect(ids).toEqual(SECTIONS.map((k) => `req-tab-${k}`));
    // Labels only: no row counts, so switching requests never moves a tab.
    await waitFor(() => expect(text(must('req-tab-params'))).toBe('Params'));
    expect(text(must('req-tab-headers'))).toBe('Headers');
  });

  it('ac18_f_cookies_link_and_snippet_button_at_the_end_of_the_row', async () => {
    const ran: CommandId[] = [];
    defineCommands({
      'cookies-open': { run: () => void ran.push('cookies-open') },
      'request-code': { run: () => void ran.push('request-code') },
    });
    await mount(request());
    const bar = must('request-tabs');
    const cookies = must('cookies-open', bar);
    const snippet = must('request-snippet', bar);
    expect(snippet.querySelector('svg[class*="code-xml"]')).not.toBeNull();
    expect(bar.querySelector('[role="tablist"]')!.contains(cookies)).toBe(false);
    expect(bar.querySelector('[role="tablist"]')!.contains(snippet)).toBe(false);
    // At the end of the row, a separator keeps the Cookies link from reading as one more tab.
    const sep = must('request-tabs-sep', bar);
    const spacer = bar.querySelector('.sp')!;
    const order = [bar.querySelector('[role="tablist"]')!, spacer, sep, cookies, snippet];
    for (let i = 1; i < order.length; i++) expect(order[i - 1].compareDocumentPosition(order[i]) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(sep.nextElementSibling).toBe(cookies);
    expect(bar.lastElementChild).toBe(snippet);
    expect(sep.getAttribute('aria-hidden')).toBe('true');

    await fireEvent.click(cookies);
    await waitFor(() => expect(ran).toEqual(['cookies-open']));
    await fireEvent.click(snippet);
    await waitFor(() => expect(ran).toEqual(['cookies-open', 'request-code']));
  });

  it.for(SECTIONS)('ac18_g_single_tab_row_on_%s', async (key) => {
    await mount(request());
    await fireEvent.click(must(`req-tab-${key}`));
    await waitFor(() => expect(must(`req-tab-${key}`).getAttribute('aria-selected')).toBe('true'));
    expect(must('request-editor').querySelectorAll('[role="tablist"]')).toHaveLength(1);
  });
});
