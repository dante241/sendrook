import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { get } from 'svelte/store';
import type { Component } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { calls, mockCommands } from '../../../test/ipc-mock';
import type { Body_Serialize, TemplateField, TemplateIssue, VariableContext } from '../../bindings';
import { setLang, t } from '../../i18n';
import { notify } from '../../stores/notify';
import { env } from '../../stores/env';
import { tabs } from '../../stores/tabs';
import { setMenuBackend, type MenuEntry } from '../../native-menu';
import BodyEditor from '../body/BodyEditor.svelte';
import TemplateOverlay from './TemplateOverlay.svelte';

// Loaded by glob so the rest of this file runs while they do not exist yet.
const leakFixModules = import.meta.glob('./LeakFix.svelte', { eager: true }) as Record<string, { default?: Component<any> }>;
const leakNameModules = import.meta.glob('./leak-name.ts', { eager: true }) as Record<
  string,
  { suggestSecretName?: (issue: TemplateIssue, fieldKey: string | null) => string }
>;

const REQ = '01HXTPLOVR0000000000000R1';
const SECRET = '/home/secret-user';

const CTX: VariableContext = {
  request_id: REQ,
  revision: 1,
  variables: [
    { name: 'known', layer: 'global', value: 'K-value', prompt: false, secret: false },
    { name: 'pw', layer: 'environment', value: null, prompt: true, secret: false },
    // A variable that shares the env name must not leak into `process.env.HOME`.
    { name: 'HOME', layer: 'global', value: SECRET, prompt: false, secret: false },
  ],
  requests: ['Login'],
  issues: [],
};

// The variable card reads the environments; describes that need more mock their own world.
beforeEach(() => {
  mockCommands({
    env_list: () => ({ environments: [], globals: [], active: null, revision: 1, local: {} }),
    vars_context: () => CTX,
  });
});

afterEach(() => {
  cleanup();
  document.body.innerHTML = '';
});

function overlay(value: string, context: VariableContext | null = CTX): HTMLElement {
  // `context` is also a Svelte mount option, so props go under `props`.
  const { container } = render(TemplateOverlay, { props: { value, context } });
  const el = container.querySelector<HTMLElement>('[data-testid="template-overlay"]');
  expect(el).not.toBeNull();
  return el!;
}

/**
 * The innermost token span of `root` (by `data-template-state`) covering the name of the token
 * named `name`; how much of `{{…}}` the span wraps is the overlay's business.
 */
function span(root: ParentNode, name: string): HTMLElement {
  const found = Array.from(root.querySelectorAll<HTMLElement>('[data-template-state]'))
    .filter((s) => (s.textContent ?? '').includes(name))
    .sort((a, b) => (a.textContent ?? '').length - (b.textContent ?? '').length)[0];
  expect(found, `span for ${name}`).toBeDefined();
  return found!;
}

/** The fixed wording of message `id` in the active bundle: its text with every placeable removed. */
function fixedParts(id: string): string[] {
  const text = t(id);
  expect(text, `message ${id}`).not.toBe(id);
  const parts = text.split(/\{[^}]*\}/).map((part) => part.trim()).filter(Boolean);
  expect(parts.length, `fixed wording of ${id}`).toBeGreaterThan(0);
  return parts;
}

/** The variable card opened by resting the pointer on token span `el`. */
async function hoverCard(el: HTMLElement): Promise<HTMLElement> {
  await fireEvent.pointerEnter(el);
  return waitFor(() => {
    const card = document.querySelector<HTMLElement>('[data-testid="var-card"]');
    expect(card, 'variable card').not.toBeNull();
    return card!;
  });
}

/** What assistive tech reads as the span's description: `title` plus `aria-describedby` targets. */
function description(el: HTMLElement): string {
  const ids = (el.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean);
  const described = ids.map((id) => document.getElementById(id)?.textContent ?? '');
  return [el.getAttribute('title') ?? '', ...described].join(' ');
}

describe('AC-09.f template overlay', () => {
  it('renders a state span per token: undefined for {{nope}}, defined for a known variable', () => {
    const root = overlay('a {{nope}} b {{known}}');
    expect(span(root, 'nope').dataset.templateState).toBe('undefined');
    expect(span(root, 'known').dataset.templateState).toBe('defined');
  });

  it('inline styles hold only the runtime scroll offset (translate)', () => {
    const root = overlay('a {{nope}} b {{known}}');
    const styled = [root, ...Array.from(root.querySelectorAll<HTMLElement>('*'))].filter((el) => el.style.length > 0);
    for (const el of styled) {
      expect(Array.from(el.style).every((p) => p === 'translate'), el.outerHTML).toBe(true);
    }
  });

  it('beside the native url-input: the field stays an <input>, the overlay sits next to it', () => {
    // Harness: the URL field as RequestEditor draws it (T14 mounts it there), the overlay as its sibling.
    const field = document.createElement('div');
    document.body.append(field);
    const url = document.createElement('input');
    url.dataset.testid = 'url-input';
    url.value = 'https://{{known}}/x/{{nope}}';
    field.append(url);
    render(TemplateOverlay, { target: field, props: { value: url.value, context: CTX } });

    const input = document.querySelector<HTMLElement>('[data-testid="url-input"]')!;
    expect(input.tagName).toBe('INPUT');
    const root = input.parentElement!.querySelector<HTMLElement>('[data-testid="template-overlay"]');
    expect(root).not.toBeNull();
    expect(root!.contains(input)).toBe(false);
    expect(span(root!, 'nope').dataset.templateState).toBe('undefined');
    expect(span(root!, 'known').dataset.templateState).toBe('defined');
  });
});

describe('AC-09.g token text alternatives and hover', () => {
  it('an undefined token carries the translated `template-undefined` text alternative, not only a colour', () => {
    const root = overlay('{{nope}}');
    const text = description(span(root, 'nope')).trim();
    expect(text).not.toBe('');
    for (const part of fixedParts('template-undefined')) expect(text).toContain(part);
  });

  it('hovering a regular variable shows its value in the card, not a native tooltip', async () => {
    const root = overlay('{{known}}');
    expect(span(root, 'known').getAttribute('title')).toBeNull();
    const card = await hoverCard(span(root, 'known'));
    expect((card.querySelector('[data-testid="var-card-value-input"]') as HTMLInputElement).value).toBe('K-value');
  });

  it('hovering a prompt variable shows the translated prompt hint', async () => {
    const root = overlay('{{pw}}');
    const text = (await hoverCard(span(root, 'pw'))).textContent ?? '';
    for (const part of fixedParts('template-prompt-hint')) expect(text).toContain(part);
  });

  it('process.env tokens never show a value', () => {
    const root = overlay('{{process.env.HOME}}');
    const env = span(root, 'HOME');
    expect(description(env)).not.toContain(SECRET);
    expect(root.outerHTML).not.toContain(SECRET);
  });

  it("the input's description holds one element per undefined token, not a hand-joined sentence", async () => {
    const field = document.createElement('div');
    document.body.append(field);
    const url = document.createElement('input');
    field.append(url);
    render(TemplateOverlay, { target: field, props: { value: '{{a}} {{b}}', context: CTX } });
    await waitFor(() => expect(url.getAttribute('aria-describedby')).toBeTruthy());
    const target = document.getElementById(url.getAttribute('aria-describedby')!)!;
    const titles = ['a', 'b'].map((name) => description(span(field, name)).trim());
    expect([...target.children].map((el) => el.textContent)).toEqual(titles);
    expect(target.textContent).not.toContain('. ');
  });
});

/**
 * Where the overlay of the native field `input` lives: its nearest ancestor holding a template
 * overlay (a row may overlay several cells; each test token appears in one field only).
 */
function overlayOf(input: HTMLElement): HTMLElement {
  for (let el = input.parentElement; el; el = el.parentElement) {
    if (el.querySelector('[data-testid="template-overlay"]')) return el;
  }
  throw new Error(`no template overlay beside ${input.outerHTML}`);
}

function input(container: HTMLElement, value: string): HTMLInputElement {
  const found = Array.from(container.querySelectorAll<HTMLInputElement>('input')).find((i) => i.value === value);
  expect(found, `input holding ${value}`).toBeDefined();
  return found!;
}

function world(body: Body_Serialize) {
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
    vars_context: () => CTX,
  });
}

describe('AC-09.f body form fields carry the overlay', () => {
  it('urlencoded field values', async () => {
    world({ type: 'form_urlencoded', fields: [{ key: 'a', value: 'x {{nope}}' }, { key: 'b', value: '{{known}}' }] });
    const { container } = render(BodyEditor, { id: REQ });
    await waitFor(() => {
      expect(span(overlayOf(input(container, 'x {{nope}}')), 'nope').dataset.templateState).toBe('undefined');
      expect(span(overlayOf(input(container, '{{known}}')), 'known').dataset.templateState).toBe('defined');
    });
  });

  it('multipart text part values', async () => {
    world({
      type: 'multipart',
      parts: [
        { name: 'a', enabled: true, value: { type: 'text', value: 'x {{nope}}' } },
        { name: 'b', enabled: true, value: { type: 'text', value: '{{known}}' } },
      ],
    } as Body_Serialize);
    const { container } = render(BodyEditor, { id: REQ });
    await waitFor(() => {
      expect(span(overlayOf(input(container, 'x {{nope}}')), 'nope').dataset.templateState).toBe('undefined');
      expect(span(overlayOf(input(container, '{{known}}')), 'known').dataset.templateState).toBe('defined');
    });
  });

  it('the overlay follows the text being typed, before it is committed', async () => {
    world({ type: 'form_urlencoded', fields: [{ key: 'a', value: 'x' }] });
    const { container } = render(BodyEditor, { id: REQ });
    const field = await waitFor(() => input(container, 'x'));
    field.value = 'x {{known}}';
    await fireEvent.input(field);
    await waitFor(() => expect(span(overlayOf(field), 'known').dataset.templateState).toBe('defined'));
  });

  it('multipart text being typed is what the overlay colours', async () => {
    world({ type: 'multipart', parts: [{ name: 'a', enabled: true, value: { type: 'text', value: 'x' } }] } as Body_Serialize);
    const { container } = render(BodyEditor, { id: REQ });
    const field = await waitFor(() => input(container, 'x'));
    field.value = 'x {{nope}}';
    await fireEvent.input(field);
    await waitFor(() => expect(span(overlayOf(field), 'nope').dataset.templateState).toBe('undefined'));
  });
});

describe('AC-09.c template overlay follows the engine warnings (ctx.issues)', () => {
  const warn = (code: string, name: string) => ({ code, args: { name }, message: code });
  const LOOP: VariableContext = {
    ...CTX,
    variables: [
      ...CTX.variables,
      { name: 'a', layer: 'global', value: '{{b}}', prompt: false, secret: false },
      { name: 'b', layer: 'global', value: '{{a}}', prompt: false, secret: false },
    ],
    issues: [
      { field: { type: 'url' }, start: 0, end: 9, diagnostic: warn('template.unknown_dynamic', '$nope') },
      { field: { type: 'url' }, start: 10, end: 30, diagnostic: warn('template.undefined', 'process.env.NOPE') },
      { field: { type: 'url' }, start: 31, end: 36, diagnostic: warn('template.recursion', 'a') },
    ],
  };
  const TEXT = '{{$nope}} {{process.env.NOPE}} {{a}}';

  it('unknown dynamic, undefined process.env and cyclic variables are problems with the engine reason', () => {
    const { container } = render(TemplateOverlay, { props: { value: TEXT, context: LOOP, field: { type: 'url' } } });
    for (const [name, code] of [
      ['$nope', 'template-unknown_dynamic'],
      ['NOPE', 'template-undefined'],
      ['{{a}}', 'template-recursion'],
    ]) {
      const s = span(container, name);
      expect(s.dataset.templateState, name).toBe('undefined');
      for (const part of fixedParts(code)) expect(description(s), name).toContain(part);
    }
  });

  it('a warning on another field does not colour this one', () => {
    const field = { type: 'header', index: 0, part: 'value' } as const;
    const { container } = render(TemplateOverlay, { props: { value: TEXT, context: LOOP, field } });
    expect(span(container, '$nope').dataset.templateState).toBe('dynamic');
    expect(span(container, 'NOPE').dataset.templateState).toBe('env');
    expect(span(container, '{{a}}').dataset.templateState).toBe('defined');
  });

  it('a malformed response(...) reference is a problem', () => {
    const s = span(overlay('{{response("Login").token}}'), 'response');
    expect(s.dataset.templateState).toBe('undefined');
    for (const part of fixedParts('template-invalid_response')) expect(description(s)).toContain(part);
  });
});

describe('AC-06.b / AC-09.f spans are UTF-16 offsets', () => {
  // The engine reports `variable_context` issues in UTF-16 (`é {{missing}}` → 2..13,
  // `😀{{x}}` → 2..7); the overlay must place its token spans on the same units.
  it.each([
    ['é {{missing}}', 'missing', 2, 13],
    ['😀{{x}}', 'x', 2, 7],
    ['Đăng nhập {{nope}} 😀', 'nope', 10, 18],
  ])('%s marks %s undefined at UTF-16 %i..%i and selects exactly that range', async (value, name, start, end) => {
    const field = document.createElement('div');
    document.body.append(field);
    const url = document.createElement('input');
    url.value = value;
    field.append(url);
    render(TemplateOverlay, { target: field, props: { value, context: CTX } });
    const root = field.querySelector<HTMLElement>('[data-testid="template-overlay"]')!;
    const token = span(root, name);
    expect(token.dataset.templateState).toBe('undefined');
    expect(token.textContent).toBe(value.slice(start, end));
    expect(root.textContent?.startsWith(value)).toBe(true);
    await waitFor(() => expect(url.getAttribute('aria-describedby')).toBeTruthy());
    token.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
    expect([url.selectionStart, url.selectionEnd]).toEqual([start, end]);
  });
});

// ---------------------------------------------------------------- M3B secrets

const TOKEN = 'abcdefgh12345678';
const BEARER = `Bearer ${TOKEN}`;
const HEADER0: TemplateField = { type: 'header', index: 0, part: 'value' };

/** `secret.plaintext` issue of kind `kind` at UTF-16 `start..end` of `field`. */
function leakIssue(field: TemplateField, start: number, end: number, kind: string): TemplateIssue {
  return {
    field,
    start,
    end,
    diagnostic: { code: 'secret.plaintext', args: { kind, field: field.type }, message: 'secret.plaintext' },
  };
}

describe('AC-05.h secret variable hover in the overlay', () => {
  const SENTINEL = 'VALUE-sentinel-Ω';
  // The value is set only to prove the hover never shows it; the engine sends `null` for secrets.
  const secretCtx = (value: string | null): VariableContext => ({
    ...CTX,
    variables: [...CTX.variables, { name: 'token', layer: 'environment', value, prompt: false, secret: true }],
  });
  /** Hover / tooltip text of the token span in any form: title, aria label or description, on it or inside it. */
  const hoverText = (el: HTMLElement): string =>
    [el, ...Array.from(el.querySelectorAll<HTMLElement>('*'))]
      .flatMap((e) => [description(e), e.getAttribute('aria-label') ?? ''])
      .join(' ')
      .trim();

  afterEach(() => setLang('en'));

  it('ac05_h_overlay_secret_label_not_value', () => {
    for (const ctx of [secretCtx(SENTINEL), secretCtx(null)]) {
      const root = overlay('https://x/{{token}}', ctx);
      const text = hoverText(span(root, 'token'));
      expect(text.toLowerCase()).toContain('secret');
      expect(document.body.outerHTML).not.toContain(SENTINEL);
      cleanup();
    }
  });

  it('ac05_h_overlay_secret_label_translated', () => {
    const en = hoverText(span(overlay('{{token}}', secretCtx(null)), 'token'));
    cleanup();
    setLang('vi');
    const vi = hoverText(span(overlay('{{token}}', secretCtx(null)), 'token'));
    expect(vi).not.toBe('');
    expect(vi).not.toBe(en);
  });
});

describe('AC-21.e overlay marks the leaked span', () => {
  const leakCtx = (kind: string): VariableContext => ({
    ...CTX,
    issues: [leakIssue(HEADER0, 7, 7 + TOKEN.length, kind)],
  });
  const leakSpan = (kind: string): HTMLElement => {
    const { container } = render(TemplateOverlay, { props: { value: BEARER, context: leakCtx(kind), field: HEADER0 } });
    const s = container.querySelector<HTMLElement>('[data-template-state="leak"]');
    expect(s, 'leak span').not.toBeNull();
    return s!;
  };

  afterEach(() => setLang('en'));

  it('ac21_e_overlay_leak_state_on_issue_span', () => {
    expect(leakSpan('bearer').textContent).toBe(TOKEN);
  });

  it('ac21_e_overlay_leak_title_translated_by_kind', () => {
    const bearer = description(leakSpan('bearer')).trim();
    expect(bearer).not.toBe('');
    expect(bearer).not.toContain('secret.plaintext');
    expect(bearer).not.toContain('secret-plaintext');
    cleanup();
    const other = description(leakSpan('sensitive_header')).trim();
    expect(other).not.toBe('');
    expect(other).not.toBe(bearer);
    cleanup();
    setLang('vi');
    const vi = description(leakSpan('bearer')).trim();
    expect(vi).not.toBe('');
    expect(vi).not.toBe(bearer);
  });
});

describe('AC-21.e suggested secret name (D24)', () => {
  const suggest = () => {
    const fn = Object.values(leakNameModules)[0]?.suggestSecretName;
    expect(typeof fn, 'leak-name.ts exports suggestSecretName').toBe('function');
    return fn!;
  };

  it('ac21_e_name_header_param_snake_case_token', () => {
    expect(suggest()(leakIssue(HEADER0, 7, 23, 'bearer'), 'Authorization')).toBe('authorization_token');
    expect(suggest()(leakIssue(HEADER0, 0, 16, 'sensitive_header'), 'X-Api-Key')).toBe('x_api_key_token');
    expect(suggest()(leakIssue({ type: 'param', index: 0, part: 'value' }, 0, 16, 'sensitive_query'), 'access_token')).toBe(
      'access_token_token',
    );
  });

  it('ac21_e_name_auth_field', () => {
    expect(suggest()(leakIssue({ type: 'auth', key: 'password' }, 0, 8, 'auth_field'), null)).toBe('password');
    expect(suggest()(leakIssue({ type: 'auth', key: 'token' }, 0, 16, 'auth_field'), null)).toBe('token');
  });

  it('ac21_e_name_body_url_kind', () => {
    expect(suggest()(leakIssue({ type: 'body' }, 0, 20, 'aws_access_key'), null)).toBe('aws_access_key');
    expect(suggest()(leakIssue({ type: 'url' }, 0, 20, 'jwt'), null)).toBe('jwt');
  });
});

describe('AC-21.e leak-fix quick fix', () => {
  const ENV_DEV = '01HXTPLOVR00000000000ENV1';
  const REVISION = 5;
  const request = (headers: Array<{ key: string; value: string; enabled: boolean }>, auth: unknown = { type: 'inherit' }) => ({
    id: REQ,
    name: 'Create',
    method: 'GET',
    url: 'https://api.x/items',
    params: [],
    path_params: [],
    headers,
    disabled_auto_headers: [],
    body: { type: 'none' },
    auth,
    settings: {},
  });

  type Opts = { active?: string | null; issue?: TemplateIssue; auth?: unknown; extract?: (a: any) => unknown };

  async function world(opts: Opts = {}) {
    const issue = opts.issue ?? leakIssue(HEADER0, 7, 7 + TOKEN.length, 'bearer');
    let current = request([{ key: 'Authorization', value: BEARER, enabled: true }], opts.auth);
    mockCommands({
      request_get: () => ({ request: current, dirty: false, conflict: null }),
      env_list: () => ({
        environments: [{ id: ENV_DEV, name: 'dev', variables: [] }],
        globals: [],
        active: opts.active === undefined ? ENV_DEV : opts.active,
        revision: REVISION,
      }),
      vars_context: () => ({ ...CTX, revision: REVISION, issues: [issue] }),
      secret_extract:
        opts.extract ??
        ((a: any) => {
          current = request([{ key: 'Authorization', value: `Bearer {{${a.name}}}`, enabled: true }], opts.auth);
          return { request: current, dirty: true, conflict: null };
        }),
    });
    // The active environment as the app knows it: whether LeakFix reads the shared store or asks
    // `env_list` itself, both see the same answer.
    await env.load();
    return issue;
  }

  async function open(opts: Opts = {}) {
    const LeakFix = Object.values(leakFixModules)[0]?.default;
    expect(LeakFix, 'components/template/LeakFix.svelte').toBeDefined();
    const issue = await world(opts);
    const onapplied = vi.fn();
    const { getByTestId } = render(LeakFix!, { props: { requestId: REQ, issue, onapplied } });
    const root = await waitFor(() => getByTestId('leak-fix'));
    const name = await waitFor(() => {
      const el = getByTestId('leak-fix-name') as HTMLInputElement;
      expect(el.value).not.toBe('');
      return el;
    });
    return { root, name, onapplied, getByTestId };
  }

  async function apply(getByTestId: (id: string) => HTMLElement) {
    await waitFor(() => expect(getByTestId('leak-fix-scope')).toBeTruthy());
    await fireEvent.click(getByTestId('leak-fix-apply'));
    await waitFor(() => expect(calls('secret_extract')).toHaveLength(1));
    return calls('secret_extract')[0] as Record<string, unknown>;
  }

  afterEach(() => notify.clear());

  it('ac21_e_leak_fix_prefills_suggested_name', async () => {
    const { name } = await open();
    expect(name.value).toBe('authorization_token');
  });

  it('ac21_e_leak_fix_extract_once_active_env', async () => {
    const { getByTestId, onapplied } = await open();
    const call = await apply(getByTestId);
    expect(call.requestId).toBe(REQ);
    expect(call.field).toEqual(HEADER0);
    expect(call.start).toBe(7);
    expect(call.end).toBe(7 + TOKEN.length);
    expect(call.name).toBe('authorization_token');
    expect(call.scope).toEqual({ type: 'environment', id: ENV_DEV });
    expect(call.expectedRevision).toBe(REVISION);
    await waitFor(() => expect(onapplied).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 50));
    expect(calls('secret_extract')).toHaveLength(1);
  });

  it('ac21_e_leak_fix_globals_without_active_env', async () => {
    const { getByTestId } = await open({ active: null });
    const call = await apply(getByTestId);
    expect(call.scope).toEqual({ type: 'globals' });
  });

  it('ac21_e_leak_fix_confirms_edited_name', async () => {
    const { getByTestId, name } = await open();
    await fireEvent.input(name, { target: { value: 'api_token' } });
    const call = await apply(getByTestId);
    expect(call.name).toBe('api_token');
  });

  it('ac21_e_leak_fix_auth_field_name', async () => {
    const issue = leakIssue({ type: 'auth', key: 'password' }, 0, 8, 'auth_field');
    const { name, getByTestId } = await open({ issue, auth: { type: 'basic', username: 'u', password: 'hunter22' } });
    expect(name.value).toBe('password');
    const call = await apply(getByTestId);
    expect(call.field).toEqual({ type: 'auth', key: 'password' });
  });

  it('ac21_e_leak_fix_updates_draft', async () => {
    // The draft `secret_extract` answers (header 0 = `Bearer {{name}}`, dirty) reaches the app: the
    // request's tab is marked dirty, or the draft is read again (the mock then answers the new one).
    tabs.openPinned(REQ);
    try {
      const { getByTestId } = await open();
      const reads = calls('request_get').length;
      await apply(getByTestId);
      await waitFor(() => {
        const dirty = get(tabs).items.find((x) => x.requestId === REQ)?.dirty === true;
        const reread = calls('request_get').length > reads;
        expect(dirty || reread, 'draft shown after extract').toBe(true);
      });
    } finally {
      tabs.closeRequests([REQ]);
    }
  });

  it('ac21_e_leak_fix_reloads_vars_context', async () => {
    const { getByTestId } = await open();
    const before = calls('vars_context').length;
    await apply(getByTestId);
    await waitFor(() => expect(calls('vars_context').length).toBeGreaterThan(before));
  });

  it('ac21_e_leak_fix_error_toast', async () => {
    const { getByTestId, onapplied } = await open({
      extract: () => {
        throw { code: 'secret.name_taken', message: 'secret.name_taken', detail: { name: 'authorization_token' } };
      },
    });
    await apply(getByTestId);
    await waitFor(() =>
      expect(get(notify.errors).some((x) => x.error.code === 'secret.name_taken')).toBe(true),
    );
    expect(onapplied).not.toHaveBeenCalled();
  });
});

describe('variable card in templated inputs', () => {
  const ENV_DEV = '01HXTPLOVR00000000000ENV1';
  const ENV_CTX: VariableContext = {
    ...CTX,
    variables: [...CTX.variables, { name: 'host', layer: 'environment', value: 'api.dev', prompt: false, secret: false }],
  };

  async function envWorld(variables: Array<{ key: string; value: string }> = [{ key: 'host', value: 'api.dev' }]) {
    let snap = {
      environments: [{ id: ENV_DEV, name: 'dev', color: 'amber', variables }],
      globals: [],
      active: ENV_DEV,
      revision: 2,
      local: {},
    };
    mockCommands({
      env_list: () => snap,
      env_save: (a: any) => (snap = { ...snap, revision: snap.revision + 1, environments: [a.environment] }),
      vars_context: () => ENV_CTX,
    });
    await env.load();
  }

  /** A native input holding `value` with its overlay beside it, as the URL bar draws them. */
  function field(value: string): HTMLInputElement {
    const box = document.createElement('div');
    document.body.append(box);
    const url = document.createElement('input');
    url.value = value;
    box.append(url);
    render(TemplateOverlay, { target: box, props: { value, context: ENV_CTX, field: { type: 'url' } } });
    return url;
  }

  afterEach(() => setMenuBackend(null));

  it('hovering an environment token shows its value and the environment name', async () => {
    await envWorld();
    const url = field('https://{{host}}/x');
    const card = await hoverCard(span(url.parentElement!, 'host'));
    expect((card.querySelector('[data-testid="var-card-value-input"]') as HTMLInputElement).value).toBe('api.dev');
    expect(card.querySelector('[data-testid="var-card-source"]')?.textContent).toContain('dev');
  });

  it('the card closes on Escape and stays open while the pointer is in it', async () => {
    await envWorld();
    const url = field('{{host}}');
    const token = span(url.parentElement!, 'host');
    const card = await hoverCard(token);
    await fireEvent.pointerLeave(token);
    await fireEvent.pointerEnter(card.parentElement!);
    await new Promise((r) => setTimeout(r, 300));
    expect(document.querySelector('[data-testid="var-card"]')).not.toBeNull();
    await fireEvent.keyDown(card, { key: 'Escape' });
    await waitFor(() => expect(document.querySelector('[data-testid="var-card"]')).toBeNull());
  });

  it('editing the value in the card and pressing Enter saves it into the environment', async () => {
    await envWorld();
    const url = field('{{host}}');
    const card = await hoverCard(span(url.parentElement!, 'host'));
    const input = card.querySelector('[data-testid="var-card-value-input"]') as HTMLInputElement;
    await fireEvent.input(input, { target: { value: 'api.prod' } });
    await fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(calls('env_save')).toHaveLength(1));
    expect((calls('env_save')[0] as any).environment.variables).toEqual([{ key: 'host', value: 'api.prod' }]);
  });

  it('selected text → right-click → Add to Environment… → the input holds {{name}} and the variable is saved', async () => {
    await envWorld();
    const menus: MenuEntry[][] = [];
    setMenuBackend(async (items) => void menus.push(items));
    const url = field('https://api.x/users?team=core');
    const typed: string[] = [];
    url.addEventListener('input', () => typed.push(url.value));
    const start = url.value.indexOf('core');
    url.focus();
    url.setSelectionRange(start, start + 4);
    await fireEvent.contextMenu(url);
    const add = menus[0]?.find((e) => 'id' in e && e.id === 'var-card-add');
    expect(add && 'action' in add, 'Add to Environment… item').toBe(true);
    // The webview menu it replaces keeps its edit commands, run by the system on the focused input.
    expect(menus[0].flatMap((e) => ('predefined' in e ? [e.predefined] : []))).toEqual(['Cut', 'Copy', 'Paste', 'SelectAll']);
    if (add && 'action' in add) await add.action();
    const name = await waitFor(() => {
      const el = document.querySelector<HTMLInputElement>('[data-testid="var-card-name"]');
      expect(el).not.toBeNull();
      return el!;
    });
    expect(document.querySelector('[data-testid="var-card-preview"]')?.textContent).toBe('core');
    await fireEvent.input(name, { target: { value: 'team' } });
    await fireEvent.click(document.querySelector('[data-testid="var-card-add"]')!);
    await waitFor(() => expect(url.value).toBe('https://api.x/users?team={{team}}'));
    expect(typed).toEqual(['https://api.x/users?team={{team}}']);
    expect((calls('env_save')[0] as any).environment.variables).toContainEqual({ key: 'team', value: 'core' });
  });

  it('a selection holding a token keeps the webview menu', async () => {
    await envWorld();
    const menus: MenuEntry[][] = [];
    setMenuBackend(async (items) => void menus.push(items));
    const url = field('{{host}}/x');
    url.setSelectionRange(0, 8);
    await fireEvent.contextMenu(url);
    expect(menus).toHaveLength(0);
  });
});
