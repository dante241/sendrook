// Badge of a request by its kind: `kindLook(kind, method)` and `MethodBadge` with its `kind` prop.
//
// Clause → test:
//   AC-19.a kindLook          ac19_a_* (GraphQL, WebSocket, SSE, HTTP as methodLook)
//   AC-19.b MethodBadge kind  ac19_b_* (the badge draws kindLook; without kind it stays methodLook)
//   AC-25.c guards            ac25_c_* (components/protocols is scanned by both no-hardcoded guards)
//   AC-25.f contrast          ac25_f_* (--m-gql, --m-stream on --sel-bg, light and dark, ≥ 4.5:1)

import { cleanup, render } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import MethodBadge from './MethodBadge.svelte';
import { setLang, t } from '../i18n';
import { kindLook, methodLook } from './method';
import type { RequestKind } from '../bindings';
import { contrastRatio, parseColor, type Color } from '../styles/color';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
const nodeProcess = (globalThis as unknown as { process: { cwd(): string; getBuiltinModule(id: string): unknown } }).process;
const fs = nodeProcess.getBuiltinModule('node:fs') as Fs;
// Vitest blanks CSS imports, so sheets and guards are read from disk (cwd = app/ui).
const readUi = (path: string) => fs.readFileSync(`${nodeProcess.cwd()}/${path}`, 'utf8');

afterEach(() => cleanup());

function badge(props: { method: string; kind?: RequestKind }): HTMLElement {
  const { container } = render(MethodBadge, { props: { testid: 'badge', ...props } });
  const el = container.querySelector<HTMLElement>('[data-testid="badge"]');
  if (!el) throw new Error('no badge');
  return el;
}

describe('kindLook', () => {
  it('ac19_a_graphql_is_gql_whatever_the_method', () => {
    expect(kindLook('graphql', 'POST')).toEqual({ cls: 'm-gql', short: 'GQL' });
  });

  it('ac19_a_websocket_is_ws_and_sse_is_sse_both_stream', () => {
    expect(kindLook('websocket', 'GET')).toEqual({ cls: 'm-stream', short: 'WS' });
    expect(kindLook('sse', 'GET')).toEqual({ cls: 'm-stream', short: 'SSE' });
  });

  it('ac19_a_http_looks_like_methodLook', () => {
    expect(kindLook('http', 'PURGE')).toEqual(methodLook('PURGE'));
    expect(kindLook('http', 'DELETE')).toEqual(methodLook('DELETE'));
    expect(kindLook('http', 'get')).toEqual(methodLook('get'));
  });
});

describe('guards cover components/protocols', () => {
  const protocolFiles = Object.keys(import.meta.glob('/src/lib/components/protocols/**/*.svelte'));

  /** The `import.meta.glob` patterns of a guard file, as regular expressions over `/src/…` paths. */
  function globsOf(source: string): RegExp[] {
    const patterns = [...source.matchAll(/import\.meta\.glob\(\s*\[?\s*'([^']+)'/g)].map((m) => m[1]);
    return patterns.map(
      (p) =>
        new RegExp(
          `^${p
            .replace(/[.+^${}()|\\]/g, '\\$&')
            .replace(/\*\*\//g, '\u0000')
            .replace(/\*/g, '[^/]*')
            .replace(/\u0000/g, '(?:.*/)?')}$`,
        ),
    );
  }

  it('ac25_c_the_protocol_editors_are_svelte_files_under_components_protocols', () => {
    expect(protocolFiles).toEqual(
      expect.arrayContaining(['/src/lib/components/protocols/GraphqlEditor.svelte', '/src/lib/components/protocols/RealtimeEditor.svelte']),
    );
  });

  it('ac25_c_both_no_hardcoded_guards_scan_every_protocol_component', () => {
    expect(protocolFiles.length).toBeGreaterThan(0);
    for (const guard of ['src/lib/i18n/no-hardcoded.test.ts', 'src/lib/styles/no-hardcoded-style.test.ts']) {
      const globs = globsOf(readUi(guard));
      for (const file of protocolFiles)
        expect(
          globs.some((g) => g.test(file)),
          `${guard} scans ${file}`,
        ).toBe(true);
    }
  });
});

describe('kind badge contrast on the selection', () => {
  const sheet = readUi('src/lib/styles/tokens.css');

  /** Custom properties declared directly in the block opened by `selector`. */
  function block(selector: string): Map<string, string> {
    const start = sheet.indexOf(`${selector} {`);
    if (start < 0) throw new Error(`no ${selector} block`);
    const body = sheet.slice(sheet.indexOf('{', start) + 1, sheet.indexOf('\n}', start));
    return new Map([...body.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
  }

  const LIGHT = block(':root');
  const THEMES: Record<string, Map<string, string>> = {
    light: LIGHT,
    dark: new Map([...LIGHT, ...block(":root[data-theme='dark']")]),
  };

  function color(name: string, vars: Map<string, string>, depth = 0): Color {
    const raw = vars.get(name);
    if (raw === undefined) throw new Error(`${name} is not defined`);
    if (depth > 10) throw new Error(`${name}: alias too deep`);
    const value = raw.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, ref: string) => {
      const c = color(ref, vars, depth + 1);
      return `rgba(${c.r * 255}, ${c.g * 255}, ${c.b * 255}, ${c.a})`;
    });
    const parsed = parseColor(value);
    if (!parsed) throw new Error(`${name}: not a colour: ${value}`);
    return parsed;
  }

  const over = (fg: Color, bg: Color): Color => {
    const m = (f: number, b: number) => f * fg.a + b * (1 - fg.a);
    return { r: m(fg.r, bg.r), g: m(fg.g, bg.g), b: m(fg.b, bg.b), a: 1 };
  };

  it.each(['light', 'dark'])('ac25_f_m_gql_and_m_stream_reach_4_5_on_sel_bg_in_%s', (theme) => {
    const vars = THEMES[theme];
    for (const ground of ['--bg', '--bg-sidebar']) {
      const back = over(color('--sel-bg', vars), over(color(ground, vars), color('--bg', vars)));
      for (const fg of ['--m-gql', '--m-stream']) {
        const ratio = contrastRatio(over(color(fg, vars), back), back);
        expect(ratio, `${theme} ${fg} on --sel-bg over ${ground}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});

describe('MethodBadge kind', () => {
  it('ac19_b_graphql_badge_reads_gql', () => {
    const el = badge({ method: 'POST', kind: 'graphql' });
    expect(el.classList.contains('m-gql')).toBe(true);
    expect(el.textContent?.trim()).toBe('GQL');
  });

  it('ac19_b_websocket_and_sse_badges_read_ws_and_sse', () => {
    const ws = badge({ method: 'GET', kind: 'websocket' });
    expect(ws.classList.contains('m-stream')).toBe(true);
    expect(ws.textContent?.trim()).toBe('WS');
    cleanup();
    const sse = badge({ method: 'GET', kind: 'sse' });
    expect(sse.classList.contains('m-stream')).toBe(true);
    expect(sse.textContent?.trim()).toBe('SSE');
  });

  it('ac19_b_http_kind_and_no_kind_keep_methodLook', () => {
    const http = badge({ method: 'PURGE', kind: 'http' });
    expect(http.classList.contains(methodLook('PURGE').cls)).toBe(true);
    expect(http.textContent?.trim()).toBe(methodLook('PURGE').short);
    cleanup();
    const plain = badge({ method: 'DELETE' });
    expect(plain.classList.contains(methodLook('DELETE').cls)).toBe(true);
    expect(plain.textContent?.trim()).toBe(methodLook('DELETE').short);
  });

  it('the tooltip of a GraphQL, WebSocket or SSE badge is the translated full name of its kind', () => {
    setLang('en');
    for (const kind of ['graphql', 'websocket', 'sse'] as const) {
      expect(badge({ method: 'GET', kind }).title).toBe(t(`request-kind-${kind}`));
      cleanup();
    }
    expect(t('request-kind-sse')).toBe('Server-Sent Events');
  });
});
