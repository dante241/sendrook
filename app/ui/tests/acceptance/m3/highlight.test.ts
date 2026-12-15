// Template highlighting without interpolation (AC-09.*): the TS tokenizer matches the shared fixture,
// CodeMirror marks defined/undefined tokens and offers completions, native inputs get an overlay,
// tokens carry translated text besides colour, JSON lint ignores tokens, the frontend never
// interpolates, and the colour/guard tests cover the new tokens and directories.

import { fireEvent, waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { history, undoDepth } from '@codemirror/commands';
import { CompletionContext, type Completion, type CompletionResult } from '@codemirror/autocomplete';
import { tokenizeTemplate } from '../../../src/lib/template-tokens';
import { classifyToken, templateCompletions, updateVariableContext, variableExtensions } from '../../../src/lib/cm/variables';
import {
  ID,
  arg,
  bootWorkspace,
  byTestId,
  calls,
  defaultRequests,
  envSnapshot,
  kv,
  lastCall,
  one,
  openRequest,
  request,
  requestTab,
  reveal,
  sendActive,
  tr,
  typeInto,
  variable,
  type Json,
} from '../harness';
import { find, settle } from '../m2/helpers';
import { describedText, lang, templateSpan, templateSpans } from './helpers';
import { RUNTIME_EXCEPTIONS, source, sourcesMatching, violations } from '../design-css';

type Fs = { readFileSync(path: URL, encoding: 'utf8'): string };
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule('node:fs') as Fs;
const read = (rel: string) => fs.readFileSync(new URL(rel, import.meta.url), 'utf8');

const FIXTURE = '../../../../../crates/template/tests/fixtures/tokens.json';
const CONTRAST = '../../../src/lib/styles/contrast.test.ts';
const GUARD = '../../../src/lib/styles/no-hardcoded-style.test.ts';
const TOKENS_CSS = '../../../src/lib/styles/tokens.css';

/** Context the engine would serve: `known`, `base` defined; `otp` a prompt; `Login` a request. */
function ctx(requestId: string = ID.list): Json {
  return {
    request_id: requestId,
    revision: 1,
    variables: [
      { name: 'known', layer: 'global', value: '1', prompt: false },
      { name: 'base', layer: 'environment', value: 'https://b', prompt: false },
      { name: 'otp', layer: 'environment', value: null, prompt: true },
    ],
    requests: ['Login'],
    issues: [],
  };
}

function view(doc: string, extensions: unknown[], cursor?: number): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  return new EditorView({
    state: EditorState.create({ doc, selection: cursor === undefined ? undefined : { anchor: cursor }, extensions: extensions as never }),
    parent,
  });
}

function marked(root: ParentNode, cls: string): string {
  return Array.from(root.querySelectorAll(`.${cls}`))
    .map((e) => e.textContent ?? '')
    .join('|');
}

/** Boots with `ID.list` patched by `patch` and `ctx()` served by `vars_context`. */
async function editorWith(patch: Json, world: Json = {}) {
  const requests = { ...defaultRequests(), [ID.list]: request(ID.list, 'List users', 'POST', 'https://api.x/users', patch) };
  const booted = await bootWorkspace({ requests, varsContexts: { [ID.list]: ctx() }, ...world });
  await openRequest(ID.list, true);
  return booted;
}

async function completions(doc: string, pos: number): Promise<CompletionResult> {
  const state = EditorState.create({ doc, selection: { anchor: pos } });
  const result = await templateCompletions(ctx())(new CompletionContext(state, pos, true));
  if (!result) throw new Error(`no completions at ${pos} in ${doc}`);
  return result;
}

function apply(v: EditorView, result: CompletionResult, option: Completion) {
  const to = result.to ?? v.state.selection.main.head;
  if (typeof option.apply === 'function') option.apply(v, option, result.from, to);
  else v.dispatch({ changes: { from: result.from, to, insert: option.apply ?? option.label } });
}

describe('AC-09.b shared tokenizer fixture', () => {
  it('AC-09.b tokenizeTemplate matches every case of crates/template/tests/fixtures/tokens.json', () => {
    const cases = JSON.parse(read(FIXTURE)) as Array<{ input: string; tokens: Json[] }>;
    expect(cases.length).toBeGreaterThanOrEqual(20);
    const inputs = cases.map((c) => c.input);
    const covers = (pred: (s: string) => boolean, what: string) => expect(inputs.some(pred), what).toBe(true);
    covers((s) => /[^\x00-\x7f]/.test(s), 'non-ASCII');
    covers((s) => /\p{Extended_Pictographic}/u.test(s), 'emoji');
    covers((s) => /\{\{\s+\w+\s+\}\}/.test(s), '{{ x }}');
    covers((s) => s.includes('{{}}'), '{{}}');
    covers((s) => s.includes('{{$uuid}}'), '{{$uuid}}');
    covers((s) => s.includes('{{process.env.HOME}}'), 'process.env');
    covers((s) => s.includes('{{response("Login").body.token}}'), 'response body');
    covers((s) => s.includes('{{response("A/B", "expired:5").header("X")}}'), 'response resend header');
    covers((s) => s.includes('{{{{x}}}}'), 'nested braces');
    covers((s) => s.includes('{{') && !s.slice(s.lastIndexOf('{{')).includes('}}'), 'unclosed');
    for (const c of cases) expect(tokenizeTemplate(c.input), c.input).toEqual(c.tokens);
  });
});

describe('AC-09.c body highlighting', () => {
  it('AC-09.c variableExtensions marks {{known}} defined and {{unknown}} undefined; dynamic and known response are not undefined', () => {
    const v = view('{"a":"{{known}}","b":"{{unknown}}"} {{$uuid}} {{response("Login").status}}', [variableExtensions(ctx())]);
    expect(marked(v.dom, 'cm-template-defined')).toContain('{{known}}');
    const undef = marked(v.dom, 'cm-template-undefined');
    expect(undef).toContain('{{unknown}}');
    expect(undef).not.toContain('{{known}}');
    expect(undef).not.toContain('$uuid');
    expect(undef).not.toContain('response(');
    v.destroy();
  });

  it('AC-09.c classifyToken: variable defined/undefined, $uuid dynamic, response to a listed request', () => {
    const kinds = (text: string) => tokenizeTemplate(text).map((t) => classifyToken(t, ctx()));
    expect(kinds('{{known}}')).toEqual(['defined']);
    expect(kinds('{{unknown}}')).toEqual(['undefined']);
    expect(kinds('{{$uuid}}')).toEqual(['dynamic']);
    expect(kinds('{{response("Login").status}}')).toEqual(['response']);
  });

  it('AC-09.c the request body editor marks tokens from vars_context', async () => {
    await editorWith({
      body: { type: 'raw', lang: 'json', text: '{"a":"{{known}}","b":"{{unknown}}","c":{{$uuid}},"d":{{response("Login").status}}}' },
    });
    await reveal('body-mode');
    await waitFor(() => expect(marked(document, 'cm-template-defined')).toContain('{{known}}'), { timeout: 3000 });
    await waitFor(() => expect(marked(document, 'cm-template-undefined')).toContain('{{unknown}}'));
    const undef = marked(document, 'cm-template-undefined');
    expect(undef).not.toContain('$uuid');
    expect(undef).not.toContain('response(');
  });
});

describe('AC-09.d context update in place', () => {
  it('AC-09.d updateVariableContext re-marks without recreating the view: selection and undo history kept', () => {
    const v = view('a {{known}} b', [history(), variableExtensions(null)]);
    v.dispatch({ changes: { from: 0, insert: 'x' } });
    v.dispatch({ selection: EditorSelection.single(3, 8) });
    const dom = v.dom;
    const parent = dom.parentElement;
    const selection = v.state.selection;
    const depth = undoDepth(v.state);
    const doc = v.state.doc.toString();
    expect(depth).toBeGreaterThan(0);
    expect(marked(dom, 'cm-template-defined')).not.toContain('{{known}}');

    updateVariableContext(v, ctx());

    expect(v.dom).toBe(dom);
    expect(dom.parentElement).toBe(parent);
    expect(dom.isConnected).toBe(true);
    expect(v.state.selection.eq(selection)).toBe(true);
    expect(undoDepth(v.state)).toBe(depth);
    expect(v.state.doc.toString()).toBe(doc);
    expect(marked(dom, 'cm-template-defined')).toContain('{{known}}');
    v.destroy();
  });
});

describe('AC-09.e completions', () => {
  it('AC-09.e after "{{ba" in "x {{ba y" offers base; choosing it gives "x {{base}} y"', async () => {
    const doc = 'x {{ba y';
    const pos = doc.indexOf('ba') + 2;
    const result = await completions(doc, pos);
    const base = result.options.find((o) => o.label === 'base');
    expect(base).toBeDefined();
    const v = view(doc, [], pos);
    apply(v, result, base!);
    expect(v.state.doc.toString()).toBe('x {{base}} y');
    v.destroy();
  });

  it('AC-09.e right after "{{" the options include $uuid, $timestamp, $randomInt, process.env. and response("', async () => {
    const doc = 'x {{';
    const labels = (await completions(doc, doc.length)).options.map((o) => o.label);
    for (const want of ['$uuid', '$timestamp', '$randomInt', 'process.env.', 'response("']) {
      expect(labels.some((l) => l.includes(want)), want).toBe(true);
    }
    expect(labels).toContain('known');
  });
});

describe('AC-09.f overlays on native inputs', () => {
  it('AC-09.f url-input stays a native <input>; its template-overlay marks {{nope}} undefined and {{base}} defined', async () => {
    await editorWith({ url: 'https://api.x/{{base}}/{{nope}}' });
    const url = await find('url-input');
    expect(url.tagName).toBe('INPUT');
    const overlay = await waitFor(() => {
      const o = byTestId('template-overlay').find((el) => el.parentElement?.contains(url));
      if (!o) throw new Error('no template-overlay next to url-input');
      return o;
    });
    // templateSpans looks for overlays below its root, so search from the url's wrapper, not the overlay itself.
    const host = overlay.parentElement!;
    await waitFor(() => expect(templateSpans(host, 'undefined').map((s) => s.textContent).join('')).toContain('{{nope}}'));
    expect(templateSpans(host, 'defined').map((s) => s.textContent).join('')).toContain('{{base}}');
  });

  it('AC-09.f KvTable value cells of params and headers carry the overlay', async () => {
    await editorWith({ params: [kv('q', '{{base}}')], headers: [kv('X-A', '{{nope}}')] });
    await requestTab('params');
    const param = await waitFor(() => {
      const r = byTestId('kv-row').find((el) => el.dataset.key === 'q');
      if (!r) throw new Error('no param row');
      return r;
    });
    await waitFor(() => expect(templateSpans(param, 'defined').length).toBeGreaterThan(0));
    await requestTab('headers');
    const header = await waitFor(() => {
      const r = byTestId('kv-row').find((el) => el.dataset.key === 'X-A');
      if (!r) throw new Error('no header row');
      return r;
    });
    await waitFor(() => expect(templateSpans(header, 'undefined').map((s) => s.textContent).join('')).toContain('{{nope}}'));
  });

  it('AC-09.f urlencoded form fields carry the overlay', async () => {
    await editorWith({ body: { type: 'form_urlencoded', fields: [kv('f', '{{nope}}')] } });
    const body = await reveal('body-editor');
    await waitFor(() => expect(templateSpans(body, 'undefined').map((s) => s.textContent).join('')).toContain('{{nope}}'));
  });

  it('AC-09.f multipart text fields carry the overlay', async () => {
    await editorWith({ body: { type: 'multipart', parts: [{ name: 'p', enabled: true, value: { type: 'text', value: '{{nope}}' } }] } });
    const body = await reveal('body-editor');
    await waitFor(() => expect(templateSpans(body, 'undefined').map((s) => s.textContent).join('')).toContain('{{nope}}'));
  });
});

describe('AC-09.g not colour only', () => {
  const url = 'https://api.x/{{base}}/{{nope}}/{{otp}}/{{process.env.HOME}}';
  // A variable that happens to share the env key: its value must never show on the process.env token.
  const world = { envSnapshot: envSnapshot({ globals: [variable('HOME', '/Users/secret')] }) };

  it('AC-09.g undefined tokens have translated text, defined ones show their value, prompts a hint, process.env no value', async () => {
    await editorWith({ url }, world);
    const nope = await templateSpan('{{nope}}');
    expect(describedText(nope)).toContain(tr('en', 'template-undefined', { name: 'nope' }));
    const base = await templateSpan('{{base}}');
    expect(base.getAttribute('title')).toBeNull();
    await fireEvent.pointerEnter(base);
    const card = await waitFor(() => {
      const el = one('var-card');
      if (!el) throw new Error('no variable card');
      return el;
    });
    const shown = card.querySelector<HTMLInputElement>('[data-testid="var-card-value-input"]')?.value ?? card.textContent;
    expect(shown).toContain('https://b');
    expect(describedText(await templateSpan('{{otp}}'))).toContain(tr('en', 'template-prompt-hint', { name: 'otp' }));
    const env = await templateSpan('{{process.env.HOME}}');
    expect(describedText(env)).not.toContain('/Users/secret');
  });

  it('AC-09.g the undefined text follows the UI language (vi)', async () => {
    await editorWith({ url }, lang('vi', world));
    const nope = await templateSpan('{{nope}}');
    expect(tr('vi', 'template-undefined', { name: 'nope' })).not.toBe(tr('en', 'template-undefined', { name: 'nope' }));
    expect(describedText(nope)).toContain(tr('vi', 'template-undefined', { name: 'nope' }));
  });
});

describe('AC-09.h JSON lint ignores template tokens', () => {
  it('AC-09.h {"n": {{num}}} has no JSON lint error', async () => {
    await editorWith({ body: { type: 'raw', lang: 'json', text: '{"n": {{num}}}' } });
    await reveal('body-mode');
    await waitFor(() => expect(document.querySelector('.cm-editor .cm-line')).not.toBeNull());
    await settle(1500);
    expect(document.querySelector('.cm-lint-marker-error')).toBeNull();
    expect(document.querySelector('.cm-lintRange-error')).toBeNull();
  });

  it('AC-09.h JSON broken outside the token is still reported', async () => {
    await editorWith({ body: { type: 'raw', lang: 'json', text: '{"n": {{num}}, "m": }' } });
    await reveal('body-mode');
    await waitFor(() => expect(document.querySelector('.cm-lint-marker-error')).not.toBeNull(), { timeout: 4000 });
  });
});

describe('AC-09.i the frontend never interpolates', () => {
  it('AC-09.i sending {{x}} passes (tab_id, id, prompt_answers) and no request_edit carries the resolved value', async () => {
    const secret = 'RESOLVED-VALUE-9f1';
    await editorWith(
      { url: 'https://api.x/{{x}}' },
      { envSnapshot: envSnapshot({ globals: [variable('x', secret)] }), varsContexts: {} },
    );
    const url = await find('url-input');
    await typeInto(url, 'https://api.x/{{x}}/more');
    const tab = await sendActive();
    const send = lastCall('request_send');
    expect(typeof tab).toBe('string');
    expect(arg(send, 'id')).toBe(ID.list);
    expect(arg(send, 'prompt_answers')).toEqual({});
    expect(arg(send, 'tab_id')).toBe(tab);
    const edits = JSON.stringify(calls('request_edit' as never));
    expect(edits).toContain('{{x}}');
    expect(edits).not.toContain(secret);
    expect(JSON.stringify(send)).not.toContain(secret);
    expect(one('url-input')).not.toBeNull();
    expect((one('url-input') as HTMLInputElement).value).not.toContain(secret);
  });
});

describe('AC-09.j colour tokens and style guard', () => {
  it('AC-09.j contrast.test.ts checks the template variable colour at 4.5:1 in light and dark; the other variable states alias checked colours', () => {
    const contrast = read(CONTRAST);
    expect(contrast).toContain("'--var-fg'");
    expect(contrast).toMatch(/4\.5/);
    expect(contrast).toMatch(/\bLIGHT\b/);
    expect(contrast).toMatch(/\bDARK\b/);
    const tokens = read(TOKENS_CSS);
    expect(tokens.split('--var-fg:').length - 1, '--var-fg in light and dark').toBeGreaterThanOrEqual(2);
    expect(tokens).toMatch(/--var-bad-fg:\s*var\(--err\)/);
    expect(tokens).toMatch(/--var-dyn-fg:\s*var\(--c-kw\)/);
    expect(tokens).toMatch(/--var-leak-fg:\s*var\(--warn\)/);
  });

  it('AC-09.j no-hardcoded-style.test.ts scans the new component dirs and cm/variables.ts; overlay geometry is allowlisted', () => {
    const guard = read(GUARD);
    const globsAllSvelte = guard.includes("'/src/**/*.svelte'");
    const svelte = import.meta.glob('/src/lib/components/{template,env,config,prompt}/**/*.svelte');
    for (const dir of ['template', 'env', 'config', 'prompt']) {
      const has = Object.keys(svelte).some((p) => p.startsWith(`/src/lib/components/${dir}/`));
      expect(has, `components/${dir} has Svelte files`).toBe(true);
      expect(globsAllSvelte || guard.includes(`components/${dir}`), `guard covers components/${dir}`).toBe(true);
    }
    expect(Object.keys(import.meta.glob('/src/lib/cm/variables.ts'))).toHaveLength(1);
    expect(guard.includes("'/src/lib/cm/*.ts'") || guard.includes('cm/variables.ts')).toBe(true);
    const geometry = /RUNTIME_GEOMETRY[^=]*=\s*\{([\s\S]*?)\};/.exec(guard)?.[1] ?? '';
    const overlay = /'lib\/components\/template\/[^']+\.svelte'\s*:\s*\[([^\]]*)\]/.exec(geometry)?.[1] ?? '';
    expect(overlay).toContain("'translate'");
    expect(overlay).not.toContain("'inline-size'");
  });
});

describe('AC-09.j design-css runtime exceptions', () => {
  const OVERLAY = 'lib/components/template/TemplateOverlay.svelte';

  it('AC-09.j RUNTIME_EXCEPTIONS lets TemplateOverlay.svelte set only translate at runtime', () => {
    const allowed = RUNTIME_EXCEPTIONS[OVERLAY];
    expect(allowed, OVERLAY).toBeDefined();
    expect(allowed.test('translate'), 'translate').toBe(true);
    for (const prop of ['inline-size', 'color', 'left', 'inset-inline-start', 'translate-x', 'max-inline-size']) {
      expect(allowed.test(prop), prop).toBe(false);
    }
    const geometry = /RUNTIME_GEOMETRY[^=]*=\s*\{([\s\S]*?)\};/.exec(read(GUARD))?.[1] ?? '';
    const unit = /'lib\/components\/template\/TemplateOverlay\.svelte'\s*:\s*\[([^\]]*)\]/.exec(geometry)?.[1] ?? '';
    const props = [...unit.matchAll(/'([^']+)'/g)].map((m) => m[1]).sort();
    expect(props, 'unit guard and design-css agree').toEqual(['translate']);
  });

  it('AC-09.j the M3 component dirs and cm/variables.ts have no hard-coded style', () => {
    const files = sourcesMatching(/^lib\/(components\/(template|env|config|prompt)\/.*\.svelte|cm\/variables\.ts)$/);
    const dirs = new Set(files.map(([p]) => (p.startsWith('lib/cm/') ? p : p.split('/').slice(0, 3).join('/'))));
    for (const d of ['lib/components/template', 'lib/components/env', 'lib/components/config', 'lib/components/prompt', 'lib/cm/variables.ts']) {
      expect(dirs.has(d), d).toBe(true);
    }
    expect(files.flatMap(([p, src]) => violations(p, src))).toEqual([]);
  });

  it('AC-09.j the overlay exception is narrow: a runtime colour on TemplateOverlay.svelte is still a violation', () => {
    const src = source(OVERLAY);
    expect(violations(OVERLAY, src)).toEqual([]);
    const broken = src.replace('style:translate={`${-scroll}px`}', 'style:translate={`${-scroll}px`} style:color={`#${scroll}f0`}');
    expect(broken).not.toBe(src);
    expect(violations(OVERLAY, broken).map((v) => v.prop)).toContain('color');
  });
});
