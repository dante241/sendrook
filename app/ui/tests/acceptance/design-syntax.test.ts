// Syntax colours: the CodeMirror highlight style and the response JSON tree
// both colour code only through the code tokens `--c-*` (invalid code may use `--err`).

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { syntaxHighlightStyle } from '../../src/lib/cm/index';
import { parseCss, selectors, source } from './design-css';
import { ID, bootWorkspace, defaultRequests, openRequest, request, responseView, reveal, showResponse, type Json } from './harness';

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock('@tauri-apps/plugin-dialog', () => dialog);

const KINDS = ['key', 'string', 'number', 'boolean', 'null'];
/** Code token (`--c-*`) of each syntax kind of the JSON tree. */
const CODE_TOKEN: Record<string, string> = { key: 'key', string: 'str', number: 'num', boolean: 'bool', null: 'null' };
const JSON_TEXT = '{"a":"x","n":1,"b":true,"z":null}';

function kinds(): Set<string> {
  return new Set([...document.querySelectorAll<HTMLElement>('[data-syntax]')].map((el) => el.dataset.syntax ?? ''));
}

async function viewer(mime: string, body: string, world: Json = {}) {
  await bootWorkspace({ responseBody: body, ...world });
  await showResponse(
    ID.list,
    responseView({
      bodyText: body,
      headers: [['Content-Type', mime]],
      body: { len: body.length, mime, is_text: true, wire_len: null },
    }),
  );
}

describe('syntax colours', () => {
  it('the editor highlight style colours every tag with a syntax token', () => {
    const specs = syntaxHighlightStyle.specs as Json[];
    expect(specs.length).toBeGreaterThan(0);
    for (const spec of specs) {
      if (spec.color === undefined) continue;
      expect(spec.color).toMatch(/^var\(--(c-[a-z-]+|err)\)$/);
    }
    expect(specs.some((s) => s.color !== undefined)).toBe(true);
  });

  it('the body editor applies that highlight style', async () => {
    const r = request(ID.list, 'List users', 'POST', 'https://api.x/users', { body: { type: 'raw', lang: 'json', text: '{"a":1}' } });
    await bootWorkspace({ requests: { ...defaultRequests(), [ID.list]: r } });
    await openRequest(ID.list, true);
    await reveal('body-mode');
    const classes = new Set(
      (syntaxHighlightStyle.specs as Json[]).flatMap((s) => {
        const tags = Array.isArray(s.tag) ? s.tag : [s.tag];
        return tags.map((t: Json) => syntaxHighlightStyle.style([t])).filter(Boolean);
      }),
    );
    expect(classes.size).toBeGreaterThan(0);
    await waitFor(() => {
      const spans = [...document.querySelectorAll('.cm-content span')];
      expect(spans.some((s) => [...s.classList].some((c) => classes.has(c)))).toBe(true);
    });
  });

  it('the pretty JSON tree marks keys, strings, numbers, booleans and null', async () => {
    await viewer('application/json', JSON_TEXT);
    await fireEvent.change(await reveal('resp-view'), { target: { value: 'pretty' } });
    await waitFor(() => expect([...kinds()].sort()).toEqual(expect.arrayContaining(KINDS)));
  });

  it('the JSON tree colours each kind with its syntax token', () => {
    const css = [...source('lib/components/viewer/BodyView.svelte').matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)]
      .map((m) => m[1])
      .join('\n');
    const rules = parseCss(css);
    for (const kind of KINDS) {
      const own = rules.filter((r) => selectors(r).some((s) => s.replace(/:global\((.*)\)/, '$1').includes(`[data-syntax=${kind}]`)));
      expect(own.length, kind).toBeGreaterThan(0);
      expect(
        own.some((r) => r.decls.some((d) => d.prop === 'color' && d.value === `var(--c-${CODE_TOKEN[kind]})`)),
        kind,
      ).toBe(true);
    }
  });

  it('plain text bodies carry no syntax marks', async () => {
    await viewer('text/plain', 'just words, true and 1');
    const body = await reveal('response-body');
    await waitFor(() => expect(body.textContent).toContain('just words'));
    expect(kinds().size).toBe(0);
  });
});
