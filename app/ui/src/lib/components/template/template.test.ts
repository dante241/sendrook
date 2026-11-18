import { cleanup, fireEvent, render, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { mockCommands } from '../../../test/ipc-mock';
import type { Body_Serialize, VariableContext } from '../../bindings';
import { t } from '../../i18n';
import BodyEditor from '../body/BodyEditor.svelte';
import TemplateOverlay from './TemplateOverlay.svelte';

const REQ = '01HXTPLOVR0000000000000R1';
const SECRET = '/home/secret-user';

const CTX: VariableContext = {
  request_id: REQ,
  revision: 1,
  variables: [
    { name: 'known', layer: 'global', value: 'K-value', prompt: false },
    { name: 'pw', layer: 'environment', value: null, prompt: true },
    // A variable that shares the env name must not leak into `process.env.HOME`.
    { name: 'HOME', layer: 'global', value: SECRET, prompt: false },
  ],
  requests: ['Login'],
  issues: [],
};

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

  it('hovering a regular variable shows its value', () => {
    const root = overlay('{{known}}');
    expect(span(root, 'known').getAttribute('title')).toBe('K-value');
  });

  it('hovering a prompt variable shows the translated prompt hint', () => {
    const root = overlay('{{pw}}');
    const title = span(root, 'pw').getAttribute('title') ?? '';
    for (const part of fixedParts('template-prompt-hint')) expect(title).toContain(part);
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
    const titles = ['a', 'b'].map((name) => span(field, name).getAttribute('title'));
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
      { name: 'a', layer: 'global', value: '{{b}}', prompt: false },
      { name: 'b', layer: 'global', value: '{{a}}', prompt: false },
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
      for (const part of fixedParts(code)) expect(s.title, name).toContain(part);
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
    for (const part of fixedParts('template-invalid_response')) expect(s.title).toContain(part);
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
