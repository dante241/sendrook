// Secret hover and leak marking (AC-05.h, AC-21.e–f): a `{{token}}` naming a secret variable shows a
// translated "secret" label and never a value; `secret.plaintext` issues mark their span (`leak` state
// in the overlay, `.cm-template-leak` in CodeMirror) with a title translated by kind; the `leak-fix`
// quick fix suggests a name, picks the scope (active env, else Globals) and calls `secret_extract`
// once, then shows the new draft and reloads `vars_context`; leak colours reach 4.5:1.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import * as cmVariables from '../../../src/lib/cm/variables';
import {
  ID,
  arg,
  callCount,
  defaultRequests,
  errorInfo,
  kv,
  lastCall,
  menuItems,
  openMenu,
  one,
  openRequest,
  request,
  requestTab,
  reveal,
  toast,
  tr,
  type Json,
} from '../harness';
import { find, settle, trCode } from '../m2/helpers';
import { describedText, lang, templateSpan, templateSpans } from '../m3/helpers';
import { Palette, source, tokenRules, type Ctx } from '../design-css';
import { ENV, bootM3b, info, kvRow, leakIssue, messagesIn, secretWorld, varsCtx, visibleText, type M3bOptions } from './helpers';

const TOKEN = 'abcdefgh12345678';
const BEARER = `Bearer ${TOKEN}`;
const HEADER0 = { type: 'header', index: 0, part: 'value' };
const SENTINEL = 'REVEALED-sentinel-Ω';

function listWith(patch: Json): Record<string, Json> {
  return {
    ...defaultRequests(),
    [ID.list]: request(ID.list, 'List users', 'POST', 'https://api.x/users', patch),
  };
}

function cmView(doc: string, extensions: unknown[]): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  return new EditorView({
    state: EditorState.create({ doc, extensions: extensions as never }),
    parent,
  });
}

/** `[data-template-state]` element of CodeMirror `root` whose text includes `text`. */
function cmToken(root: ParentNode, text: string): HTMLElement {
  const el = Array.from(root.querySelectorAll<HTMLElement>('[data-template-state]')).find((e) => (e.textContent ?? '').includes(text));
  if (!el) throw new Error(`no CodeMirror token ${text}`);
  return el;
}

const SECRET_CTX = varsCtx(ID.list, [info('token', 'environment', null, { secret: true }), info('base', 'environment', 'https://b')]);

describe('AC-05.h secret hover', () => {
  it('ac05_h_codemirror_secret_title_no_value', async () => {
    // The card reads the environments: run it inside the booted app.
    await bootM3b({ envSnapshot: secretWorld() });
    const doc = '{"a":"{{token}}"}';
    const v = cmView(doc, [cmVariables.variableExtensions(SECRET_CTX)]);
    const token = cmToken(v.dom, '{{token}}');
    expect(token.getAttribute('data-template-state')).not.toBe('undefined');
    // Hovering shows the variable card (jsdom has no layout: the pointer is placed by position).
    const pos = doc.indexOf('token');
    v.posAtCoords = (() => pos) as typeof v.posAtCoords;
    v.coordsAtPos = (() => ({ left: 0, right: 0, top: 0, bottom: 0 })) as typeof v.coordsAtPos;
    token.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, clientX: 0, clientY: 0 }));
    const card = await waitFor(() => {
      const el = v.dom.querySelector<HTMLElement>('.cm-tooltip [data-testid="var-card"]');
      if (!el) throw new Error('no variable card');
      return el;
    });
    const title = card.textContent ?? '';
    expect(title).not.toBe('');
    expect(title).not.toContain(tr('en', 'template-undefined', { name: 'token' }));
    expect(messagesIn('en', title, { name: 'token' }).length, `"${title}" carries a translated label`).toBeGreaterThan(0);
    expect(title.toLowerCase()).toContain('secret');
    v.destroy();
  });

  async function overlaySpan(language: 'en' | 'vi'): Promise<HTMLElement> {
    await bootM3b({
      requests: listWith({ url: 'https://api.x/{{token}}' }),
      envSnapshot: secretWorld(),
      world: { varsContexts: { [ID.list]: SECRET_CTX }, ...lang(language) },
      extra: { secret_reveal: () => SENTINEL },
    });
    await openRequest(ID.list, true);
    return templateSpan('{{token}}');
  }

  it('ac05_h_overlay_secret_label_en_vi', async () => {
    const en = describedText(await overlaySpan('en'));
    expect(en.toLowerCase()).toContain('secret');
    expect(messagesIn('en', en, { name: 'token' }).length).toBeGreaterThan(0);
    expect(en).not.toContain(SENTINEL);
    await settle(50);
    expect(callCount('secret_reveal')).toBe(0);

    const vi = describedText(await overlaySpan('vi'));
    expect(messagesIn('vi', vi, { name: 'token' }).length).toBeGreaterThan(0);
    expect(vi).not.toBe(en);
    expect(vi).not.toContain(SENTINEL);
    expect(callCount('secret_reveal')).toBe(0);
  });
});

/** Boots with `ID.list` carrying a header leak (`header` = name of header 0) and opens Headers. */
async function headerLeak(header = 'Authorization', kind = 'bearer', opts: M3bOptions = {}): Promise<HTMLElement> {
  const value = header === 'Authorization' ? BEARER : TOKEN;
  const start = value.indexOf(TOKEN);
  await bootM3b({
    requests: listWith({ headers: [kv(header, value)] }),
    envSnapshot: secretWorld(),
    ...opts,
    world: {
      varsContexts: {
        [ID.list]: varsCtx(
          ID.list,
          [],
          [
            leakIssue(HEADER0, start, start + TOKEN.length, kind, {
              index: '0',
            }),
          ],
        ),
      },
      ...(opts.world ?? {}),
    },
  });
  await openRequest(ID.list, true);
  await requestTab('headers');
  const row = await kvRow(document, header);
  return waitFor(() => {
    const span = templateSpans(row, 'leak')[0];
    if (!span) throw new Error('no leak span');
    return span;
  });
}

/** Opens the quick fix of a leak span: click, else hover/focus+Enter, else a context-menu entry. */
async function openLeakFix(span: HTMLElement): Promise<HTMLElement> {
  const wait = (ms: number) =>
    waitFor(
      () => {
        const el = one('leak-fix');
        if (!el) throw new Error('leak-fix not open');
        return el;
      },
      { timeout: ms },
    );
  await fireEvent.click(span);
  try {
    return await wait(600);
  } catch {
    // next way
  }
  await fireEvent.mouseEnter(span);
  await fireEvent.mouseOver(span);
  span.focus();
  await fireEvent.keyDown(span, { key: 'Enter' });
  try {
    return await wait(600);
  } catch {
    // next way
  }
  const { menu } = await openMenu(span);
  const entry = menuItems(menu).find((i) => /leak|secret/i.test(i.id));
  if (!entry) throw new Error('no way to open leak-fix');
  await entry.action();
  return wait(2000);
}

describe('AC-21.e leak marking', () => {
  it('ac21_e_overlay_leak_state_translated_title', async () => {
    const span = await headerLeak();
    expect(span.textContent).toBe(TOKEN);
    const bearer = describedText(span);
    expect(messagesIn('en', bearer, { kind: 'bearer', field: 'header', index: '0' }).length, bearer).toBeGreaterThan(0);

    const other = describedText(await headerLeak('X-Api-Key', 'sensitive_header'));
    expect(other).not.toBe(bearer);

    const vi = describedText(await headerLeak('Authorization', 'bearer', { world: lang('vi') }));
    expect(messagesIn('vi', vi, { kind: 'bearer', field: 'header', index: '0' }).length, vi).toBeGreaterThan(0);
    expect(vi).not.toBe(bearer);
  });

  it('ac21_e_codemirror_leak_class', async () => {
    const text = '"AKIAIOSFODNN7EXAMPLE"';
    await bootM3b({
      requests: listWith({ body: { type: 'raw', lang: 'json', text } }),
      world: {
        varsContexts: {
          [ID.list]: varsCtx(ID.list, [], [leakIssue({ type: 'body' }, 1, 21, 'aws_access_key')]),
        },
      },
    });
    await openRequest(ID.list, true);
    await reveal('body-mode');
    await waitFor(
      () => {
        const marked = Array.from(document.querySelectorAll('.cm-template-leak'))
          .map((e) => e.textContent ?? '')
          .join('');
        expect(marked).toBe('AKIAIOSFODNN7EXAMPLE');
      },
      { timeout: 3000 },
    );
  });

  it('ac21_e_leak_decorations_export', () => {
    const leakDecorations = (cmVariables as Json).leakDecorations as ((ctx: Json) => Json) | undefined;
    expect(typeof leakDecorations).toBe('function');
    const ctx = varsCtx(ID.list, [], [leakIssue({ type: 'body' }, 1, 21, 'aws_access_key')]);
    const ranges: Array<{ from: number; to: number; spec: Json }> = [];
    for (let cur = leakDecorations!(ctx).iter(); cur.value; cur.next()) ranges.push({ from: cur.from, to: cur.to, spec: cur.value.spec });
    const leak = ranges.find((r) => r.from === 1 && r.to === 21);
    expect(leak, JSON.stringify(ranges.map(({ from, to }) => [from, to]))).toBeDefined();
    expect(`${leak!.spec.class ?? ''} ${leak!.spec.attributes?.class ?? ''}`).toContain('cm-template-leak');
    expect(leakDecorations!(null).size).toBe(0);
  });

  it('ac21_e_suggest_secret_name', () => {
    const modules = import.meta.glob('/src/lib/components/template/leak-name.ts', { eager: true }) as Record<string, Json>;
    const suggest = Object.values(modules)[0]?.suggestSecretName as ((issue: Json, key: string | null) => string) | undefined;
    expect(typeof suggest, 'components/template/leak-name.ts exports suggestSecretName').toBe('function');
    expect(suggest!(leakIssue(HEADER0, 7, 23, 'bearer'), 'Authorization')).toBe('authorization_token');
    expect(suggest!(leakIssue(HEADER0, 0, 12, 'sensitive_header'), 'X-Api-Key')).toBe('x_api_key_token');
    expect(suggest!(leakIssue({ type: 'param', index: 0, part: 'value' }, 0, 8, 'sensitive_query'), 'access_token')).toBe(
      'access_token_token',
    );
    expect(suggest!(leakIssue({ type: 'auth', key: 'password' }, 0, 8, 'auth_field'), null)).toBe('password');
    expect(suggest!(leakIssue({ type: 'body' }, 0, 20, 'aws_access_key'), null)).toBe('aws_access_key');
  });
});

describe('AC-21.e quick fix', () => {
  /** `secret_extract` that rewrites header 0 to `Bearer {{name}}` like the engine. */
  function extract(state: { requests?: Record<string, Json> }) {
    return (a: Json) => {
      const id = arg(a, 'request_id');
      const r = state.requests![id];
      const next = {
        ...r,
        headers: [kv(r.headers[0].key, `Bearer {{${a.name}}}`)],
      };
      state.requests![id] = next;
      return { request: next, dirty: true, conflict: null };
    };
  }

  async function applyFix(envSnapshot: Json): Promise<HTMLElement> {
    const ref: { requests?: Record<string, Json> } = {};
    const requests = listWith({ headers: [kv('Authorization', BEARER)] });
    ref.requests = requests;
    const span = await headerLeak('Authorization', 'bearer', {
      requests,
      envSnapshot,
      extra: { secret_extract: extract(ref) },
    });
    const fix = await openLeakFix(span);
    expect(((await find('leak-fix-name', fix)) as HTMLInputElement).value).toBe('authorization_token');
    await find('leak-fix-scope', fix);
    await fireEvent.click(await find('leak-fix-apply', fix));
    await waitFor(() => expect(callCount('secret_extract')).toBe(1));
    return fix;
  }

  it('ac21_e_quick_fix_env_default_extract_once', async () => {
    await applyFix(secretWorld());
    const call = lastCall('secret_extract');
    expect(arg(call, 'request_id')).toBe(ID.list);
    expect(call.field).toEqual(HEADER0);
    expect(call.start).toBe(7);
    expect(call.end).toBe(23);
    expect(call.name).toBe('authorization_token');
    expect(call.scope).toEqual({ type: 'environment', id: ENV.dev });
    expect(arg(call, 'expected_revision')).toBe(3);
    const row = await kvRow(document, 'Authorization');
    await waitFor(() => expect(visibleText(row)).toContain('Bearer {{authorization_token}}'));
    expect(visibleText(row)).not.toContain(TOKEN);
    await settle(50);
    expect(callCount('secret_extract')).toBe(1);
  });

  it('ac21_e_quick_fix_reloads_vars_context', async () => {
    const ref: { requests?: Record<string, Json> } = {};
    const requests = listWith({ headers: [kv('Authorization', BEARER)] });
    ref.requests = requests;
    const span = await headerLeak('Authorization', 'bearer', {
      requests,
      extra: { secret_extract: extract(ref) },
    });
    const fix = await openLeakFix(span);
    const before = callCount('vars_context');
    await fireEvent.click(await find('leak-fix-apply', fix));
    await waitFor(() => expect(callCount('secret_extract')).toBe(1));
    await waitFor(() => expect(callCount('vars_context')).toBeGreaterThan(before));
  });

  it('ac21_e_quick_fix_globals_without_env', async () => {
    await applyFix(secretWorld({ active: null }));
    expect(lastCall('secret_extract').scope).toEqual({ type: 'globals' });
  });

  it('ac21_e_quick_fix_auth_field_name', async () => {
    await bootM3b({
      requests: listWith({
        auth: { type: 'basic', username: 'u', password: 'hunter22' },
      }),
      envSnapshot: secretWorld(),
      world: {
        varsContexts: {
          [ID.list]: varsCtx(ID.list, [], [leakIssue({ type: 'auth', key: 'password' }, 0, 8, 'auth_field')]),
        },
      },
    });
    await openRequest(ID.list, true);
    await requestTab('auth' as never);
    await find('auth-editor');
    const span = await waitFor(() => {
      const s = templateSpans(document, 'leak')[0];
      if (!s) throw new Error('no leak span on the auth field');
      return s;
    });
    const fix = await openLeakFix(span);
    expect(((await find('leak-fix-name', fix)) as HTMLInputElement).value).toBe('password');
    await fireEvent.click(await find('leak-fix-apply', fix));
    await waitFor(() => expect(callCount('secret_extract')).toBe(1));
    expect(lastCall('secret_extract').field).toEqual({
      type: 'auth',
      key: 'password',
    });
    expect(lastCall('secret_extract').name).toBe('password');
  });

  it('ac21_e_quick_fix_error_toast', async () => {
    const span = await headerLeak('Authorization', 'bearer', {
      extra: {
        secret_extract: () => {
          throw errorInfo('secret.name_taken', { name: 'authorization_token' });
        },
      },
    });
    const fix = await openLeakFix(span);
    await fireEvent.click(await find('leak-fix-apply', fix));
    const t = await toast('secret.name_taken');
    expect(trCode('en', 'secret.name_taken', { name: 'authorization_token' })).not.toBe('secret.name_taken');
    expect(t.textContent).toContain(trCode('en', 'secret.name_taken', { name: 'authorization_token' }));
    expect(callCount('secret_extract')).toBe(1);
  });
});

describe('AC-21.f leak colours', () => {
  const STATES: Array<[string, Ctx]> = [
    ['light', { theme: 'light', platform: 'linux' }],
    ['dark', { theme: 'dark', platform: 'linux' }],
    ['light, Increase Contrast', { theme: 'light', platform: 'linux', contrastMore: true }],
    ['dark, Increase Contrast', { theme: 'dark', platform: 'linux', contrastMore: true }],
  ];

  it.each(STATES)('ac21_f_leak_tokens_contrast (%s)', (_, ctx) => {
    const p = new Palette(tokenRules(), ctx);
    for (const fg of ['--var-leak-fg', '--var-leak-fg']) {
      for (const bg of ['--bg-2', '--bg']) {
        expect(p.ratio(fg, bg), `${fg} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });

  it('ac21_f_leak_tokens_declared_light_and_dark', () => {
    const tokens = source('lib/styles/tokens.css');
    // The leak colour is the warning colour, which the light and dark themes both declare.
    expect(tokens).toMatch(/--var-leak-fg:\s*var\(--warn\)/);
    expect(tokens.split('--warn:').length - 1, '--warn').toBeGreaterThanOrEqual(2);
  });
});
