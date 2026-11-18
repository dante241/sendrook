import { cleanup, render, waitFor } from '@testing-library/svelte';
import {
  CompletionContext,
  currentCompletions,
  insertCompletionText,
  startCompletion,
  type Completion,
  type CompletionResult,
} from '@codemirror/autocomplete';
import { undo, undoDepth } from '@codemirror/commands';
import { forceLinting, forEachDiagnostic } from '@codemirror/lint';
import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView, type DecorationSet } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { calls, emitEvent, mockCommands } from '../../test/ipc-mock';
import type { RawLang, TemplateField, VariableContext } from '../bindings';
import { setLang } from '../i18n';
import BodyEditor from '../components/body/BodyEditor.svelte';
import { tokenizeTemplate } from '../template-tokens';
import { createEditor } from './index';
import {
  classifyToken,
  leakDecorations,
  templateCompletions,
  tokenTitle,
  updateVariableContext,
  variableExtensions,
} from './variables';

const REQ = '01HXVARSR00000000000000R1';

const CTX: VariableContext = {
  request_id: REQ,
  revision: 1,
  variables: [
    { name: 'known', layer: 'global', value: 'K', prompt: false, secret: false },
    { name: 'base', layer: 'environment', value: 'https://api.x', prompt: false, secret: false },
    { name: 'num', layer: 'collection', value: '7', prompt: false, secret: false },
  ],
  requests: ['Login'],
  issues: [],
};

const EMPTY: VariableContext = { request_id: REQ, revision: 0, variables: [], requests: [], issues: [] };

const views: EditorView[] = [];

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  cleanup();
  document.body.innerHTML = '';
});

function editor(doc: string, ctx: VariableContext | null, lang: RawLang = 'json'): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  const view = createEditor({ parent, doc, lang, extensions: variableExtensions(ctx) });
  views.push(view);
  return view;
}

/** The text covered by `.cls` in `root`, outermost marks only, in document order. */
function covered(root: ParentNode, cls: string): string[] {
  return Array.from(root.querySelectorAll<HTMLElement>(`.${cls}`))
    .filter((el) => !el.parentElement?.closest(`.${cls}`))
    .map((el) => el.textContent ?? '');
}

/** Adjacent marks of one token may be split by nested highlight spans; join them back per token. */
function coveredText(root: ParentNode, cls: string): string {
  return covered(root, cls).join('');
}

/** The single token `text` reads as, straight from the shared tokenizer. */
function token(text: string) {
  const [only, ...rest] = tokenizeTemplate(text);
  expect(rest).toHaveLength(0);
  return only!;
}

describe('AC-09.c template highlight in the body editor', () => {
  it('marks a defined variable defined and an unknown one undefined', async () => {
    const view = editor('{"a":"{{known}}","b":"{{unknown}}"}', CTX);
    await waitFor(() => {
      expect(coveredText(view.dom, 'cm-template-defined')).toBe('{{known}}');
      expect(coveredText(view.dom, 'cm-template-undefined')).toBe('{{unknown}}');
    });
  });

  it('never marks a dynamic variable or a response of a known request undefined', async () => {
    const view = editor('{{known}} {{$uuid}} {{response("Login").status}}', CTX, 'text');
    await waitFor(() => expect(coveredText(view.dom, 'cm-template-defined')).toBe('{{known}}'));
    expect(view.dom.querySelectorAll('.cm-template-undefined')).toHaveLength(0);
  });

  it('the body editor of a request highlights with the variable context of that request', async () => {
    const request = {
      id: REQ,
      name: 'Create',
      method: 'POST',
      url: 'https://api.x/items',
      params: [],
      path_params: [],
      headers: [],
      disabled_auto_headers: [],
      body: { type: 'raw', lang: 'json', text: '{"a":"{{known}}","b":"{{unknown}}"}' },
      auth: { type: 'inherit' },
      settings: {},
    };
    mockCommands({
      request_get: () => ({ request, dirty: false, conflict: null }),
      vars_context: () => CTX,
    });
    const { container } = render(BodyEditor, { id: REQ });
    await waitFor(() => {
      expect(coveredText(container, 'cm-template-defined')).toBe('{{known}}');
      expect(coveredText(container, 'cm-template-undefined')).toBe('{{unknown}}');
    });
  });

  it('classifyToken sorts the token kinds against the context', () => {
    expect(classifyToken(token('{{known}}'), CTX)).toBe('defined');
    expect(classifyToken(token('{{unknown}}'), CTX)).toBe('undefined');
    expect(classifyToken(token('{{$uuid}}'), CTX)).toBe('dynamic');
    expect(classifyToken(token('{{process.env.HOME}}'), CTX)).toBe('env');
    expect(classifyToken(token('{{response("Login").status}}'), CTX)).toBe('response');
  });
});

describe('AC-09.c body tokens follow the engine warnings (ctx.issues)', () => {
  const warn = (code: string, name: string) => ({ code, args: { name }, message: code });

  it('marks tokens the engine flags in the body as undefined; a flag on another field does not apply', async () => {
    const doc = '{{$nope}} {{process.env.NOPE}} {{known}} {{response("Login").token}}';
    const ctx: VariableContext = {
      ...CTX,
      issues: [
        { field: { type: 'body' }, start: 0, end: 9, diagnostic: warn('template.unknown_dynamic', '$nope') },
        { field: { type: 'body' }, start: 10, end: 30, diagnostic: warn('template.undefined', 'process.env.NOPE') },
        { field: { type: 'url' }, start: 31, end: 40, diagnostic: warn('template.recursion', 'known') },
      ],
    };
    const view = editor(doc, ctx, 'text');
    await waitFor(() =>
      expect(covered(view.dom, 'cm-template-undefined')).toEqual([
        '{{$nope}}',
        '{{process.env.NOPE}}',
        '{{response("Login").token}}',
      ]),
    );
    expect(coveredText(view.dom, 'cm-template-defined')).toBe('{{known}}');
  });

  it('an issue left from older text does not mark another token now at its span', () => {
    const field = { type: 'body' } as const;
    const ctx: VariableContext = {
      ...CTX,
      variables: [...CTX.variables, { name: 'b', layer: 'global', value: 'B', prompt: false, secret: false }],
      issues: [{ field, start: 0, end: 5, diagnostic: warn('template.undefined', 'a') }],
    };
    expect(classifyToken(token('{{a}}'), ctx, field)).toBe('undefined');
    expect(classifyToken(token('{{b}}'), ctx, field)).toBe('defined');
    expect(tokenTitle(token('{{b}}'), 'defined', ctx, field)).toBe('B');
  });

  it('an issue inside the value of a variable still marks the token using it', () => {
    const field = { type: 'body' } as const;
    const ctx: VariableContext = {
      ...CTX,
      variables: [
        ...CTX.variables,
        { name: 'outer', layer: 'global', value: 'x {{inner}}', prompt: false, secret: false },
        { name: 'inner', layer: 'global', value: '{{missing}}', prompt: false, secret: false },
      ],
      issues: [{ field, start: 0, end: 9, diagnostic: warn('template.undefined', 'missing') }],
    };
    expect(classifyToken(token('{{outer}}'), ctx, field)).toBe('undefined');
    expect(classifyToken(token('{{known}}'), ctx, field)).toBe('defined');
  });

  it('completes request names from ctx.requests inside `response("`', async () => {
    const view = editor('{{response("Lo', CTX, 'text');
    view.dispatch({ selection: EditorSelection.cursor(14) });
    const result = await complete(view, 14);
    const login = result.options.find((o) => o.label === 'Login');
    expect(login).toBeDefined();
    pick(view, result, login!);
    expect(view.state.doc.toString()).toBe('{{response("Login")');
  });
});

describe('AC-09.d updating the variable context', () => {
  it('re-marks tokens in the same view, keeping selection and undo history', async () => {
    const doc = '{"a":"{{known}}"}';
    const view = editor(doc, EMPTY);
    await waitFor(() => expect(coveredText(view.dom, 'cm-template-undefined')).toBe('{{known}}'));

    view.dispatch({ changes: { from: doc.length, insert: ' ' } });
    view.dispatch({ selection: EditorSelection.single(2, 9) });
    const dom = view.dom;
    const depth = undoDepth(view.state);
    expect(depth).toBeGreaterThan(0);

    updateVariableContext(view, CTX);

    await waitFor(() => expect(coveredText(view.dom, 'cm-template-defined')).toBe('{{known}}'));
    expect(view.dom.querySelectorAll('.cm-template-undefined')).toHaveLength(0);
    expect(view.dom).toBe(dom);
    expect(dom.isConnected).toBe(true);
    expect(document.querySelectorAll('.cm-editor')).toHaveLength(1);
    expect(view.state.selection.main.anchor).toBe(2);
    expect(view.state.selection.main.head).toBe(9);
    expect(undoDepth(view.state)).toBe(depth);
    expect(undo(view)).toBe(true);
    expect(view.state.doc.toString()).toBe(doc);
  });
});

/** Applies `option` of `result` the way the completion UI does. */
function pick(view: EditorView, result: CompletionResult, option: Completion) {
  const to = result.to ?? view.state.selection.main.head;
  if (typeof option.apply === 'function') option.apply(view, option, result.from, to);
  else view.dispatch(insertCompletionText(view.state, option.apply ?? option.label, result.from, to));
}

async function complete(view: EditorView, pos: number): Promise<CompletionResult> {
  const result = await templateCompletions(CTX)(new CompletionContext(view.state, pos, false));
  expect(result).not.toBeNull();
  return result as CompletionResult;
}

describe('AC-09.e template completion', () => {
  it('after `{{ba` offers `base`, and picking it replaces the typed range', async () => {
    const view = editor('x {{ba y', CTX, 'text');
    view.dispatch({ selection: EditorSelection.cursor(6) });
    const result = await complete(view, 6);
    const base = result.options.find((o) => o.label === 'base');
    expect(base).toBeDefined();
    pick(view, result, base!);
    expect(view.state.doc.toString()).toBe('x {{base}} y');
  });

  it('offers the dynamic variables, process.env. and response(" after `{{`', async () => {
    const view = editor('{{', CTX, 'text');
    view.dispatch({ selection: EditorSelection.cursor(2) });
    const labels = (await complete(view, 2)).options.map((o) => o.label);
    for (const label of ['$uuid', '$timestamp', '$randomInt', 'process.env.', 'response("']) {
      expect(labels).toContain(label);
    }
  });

  it('the editor extensions suggest the variables while typing a template', async () => {
    const view = editor('x {{ba y', CTX, 'text');
    view.dispatch({ selection: EditorSelection.cursor(6) });
    startCompletion(view);
    await waitFor(() => expect(currentCompletions(view.state).map((o) => o.label)).toContain('base'));
  });
});

function errorCount(state: EditorState): number {
  let n = 0;
  forEachDiagnostic(state, (d) => {
    if (d.severity === 'error') n++;
  });
  return n;
}

describe('AC-09.h JSON lint around templates', () => {
  it('a template in place of a JSON value is not a syntax error; broken JSON outside it still is', async () => {
    const ok = editor('{"n": {{num}}}', CTX);
    const broken = editor('{"n": {{num}},}', CTX);
    forceLinting(ok);
    forceLinting(broken);
    await waitFor(() => expect(errorCount(broken.state)).toBeGreaterThan(0), { timeout: 3000 });
    forceLinting(ok);
    await new Promise((r) => setTimeout(r, 50));
    expect(errorCount(ok.state)).toBe(0);
  });
});

describe('AC-05.h secret variable hover in CodeMirror', () => {
  // The value is set here only to prove the hover never shows it; the engine sends `null` for secrets.
  const SENTINEL = 'VALUE-sentinel-Ω';
  const SECRET_CTX: VariableContext = {
    ...CTX,
    variables: [...CTX.variables, { name: 'token', layer: 'environment', value: SENTINEL, prompt: false, secret: true }],
  };
  const NULL_SECRET_CTX: VariableContext = {
    ...CTX,
    variables: [...CTX.variables, { name: 'token', layer: 'environment', value: null, prompt: false, secret: true }],
  };

  afterEach(() => setLang('en'));

  /**
   * What hovering `{{token}}` in the editor can show, by mechanism: the token's hover text
   * (`tokenTitle`), and the editor DOM around the marked token (a title / aria label on the mark or
   * its wrappers, or a CodeMirror tooltip opened by the hover). Any of them may carry the label.
   */
  async function hoverTexts(ctx: VariableContext): Promise<{ sources: string[]; dom: string }> {
    const tok = token('{{token}}');
    const titled = tokenTitle(tok, classifyToken(tok, ctx), ctx) ?? '';
    const view = editor('{{token}}', ctx, 'text');
    const marks = await waitFor(() => {
      const found = Array.from(view.dom.querySelectorAll<HTMLElement>('[class*="cm-template-"]')).filter((e) =>
        (e.textContent ?? '').includes('token'),
      );
      expect(found.length).toBeGreaterThan(0);
      return found;
    });
    for (const el of marks) {
      for (const type of ['mouseenter', 'mouseover', 'mousemove']) {
        el.dispatchEvent(new MouseEvent(type, { bubbles: true, clientX: 1, clientY: 1 }));
      }
    }
    await new Promise((r) => setTimeout(r, 400));
    const parts: string[] = [];
    for (const el of marks) {
      const around = [el, ...Array.from(el.querySelectorAll<HTMLElement>('*'))];
      for (let up = el.parentElement; up && view.dom.contains(up); up = up.parentElement) around.push(up);
      for (const e of around) {
        parts.push(e.getAttribute('title') ?? '', e.getAttribute('aria-label') ?? '');
        for (const id of (e.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)) {
          parts.push(document.getElementById(id)?.textContent ?? '');
        }
      }
    }
    for (const tip of Array.from(document.querySelectorAll('.cm-tooltip'))) parts.push(tip.textContent ?? '');
    const dom = parts.filter(Boolean).join(' ');
    const html = document.body.outerHTML;
    view.dom.parentElement?.remove();
    return { sources: [titled, dom], dom: `${dom} ${html}` };
  }

  it('ac05_h_codemirror_secret_hover_no_value', async () => {
    for (const ctx of [SECRET_CTX, NULL_SECRET_CTX]) {
      const { sources, dom } = await hoverTexts(ctx);
      expect(dom).not.toContain(SENTINEL);
      expect(sources.some((s) => s.toLowerCase().includes('secret')), `hover label in ${JSON.stringify(sources)}`).toBe(
        true,
      );
    }
  });

  it('ac05_h_codemirror_secret_hover_translated', async () => {
    const en = (await hoverTexts(NULL_SECRET_CTX)).sources;
    const which = en.findIndex((s) => s.toLowerCase().includes('secret'));
    expect(which, `hover label in ${JSON.stringify(en)}`).toBeGreaterThanOrEqual(0);
    setLang('vi');
    const vi = (await hoverTexts(NULL_SECRET_CTX)).sources;
    expect(vi[which]!.trim()).not.toBe('');
    expect(vi[which]).not.toBe(en[which]);
  });
});

describe('AC-21.e leak marking in CodeMirror', () => {
  const AKIA = 'AKIAIOSFODNN7EXAMPLE';
  const DOC = `{"key":"${AKIA}"}`;
  const START = DOC.indexOf(AKIA);
  const END = START + AKIA.length;
  const leak = (field: TemplateField, start: number, end: number, kind: string) => ({
    field,
    start,
    end,
    diagnostic: { code: 'secret.plaintext', args: { kind, field: field.type }, message: 'secret.plaintext' },
  });
  const LEAK_CTX: VariableContext = { ...CTX, issues: [leak({ type: 'body' }, START, END, 'aws_access_key')] };

  function ranges(set: DecorationSet): Array<{ from: number; to: number; cls: string }> {
    const out: Array<{ from: number; to: number; cls: string }> = [];
    for (let cur = set.iter(); cur.value; cur.next()) {
      const spec = cur.value.spec as { class?: string; attributes?: { class?: string } };
      out.push({ from: cur.from, to: cur.to, cls: `${spec.class ?? ''} ${spec.attributes?.class ?? ''}` });
    }
    return out;
  }

  it('ac21_e_leak_decorations_mark_issue_span', () => {
    expect(typeof leakDecorations).toBe('function');
    const found = ranges(leakDecorations(LEAK_CTX)).find((r) => r.from === START && r.to === END);
    expect(found).toBeDefined();
    expect(found!.cls).toContain('cm-template-leak');
  });

  it('ac21_e_leak_decorations_empty_without_context', () => {
    expect(typeof leakDecorations).toBe('function');
    expect(leakDecorations(null).size).toBe(0);
  });

  it('ac21_e_leak_decorations_only_secret_plaintext', () => {
    expect(typeof leakDecorations).toBe('function');
    const ctx: VariableContext = {
      ...CTX,
      issues: [
        {
          field: { type: 'body' },
          start: 0,
          end: 9,
          diagnostic: { code: 'template.undefined', args: { name: 'nope' }, message: 'template.undefined' },
        },
      ],
    };
    expect(ranges(leakDecorations(ctx)).filter((r) => r.cls.includes('cm-template-leak'))).toHaveLength(0);
  });

  /** The body editor of a JSON request holding `DOC`, fed by `vars_context` answering `ctx()`. */
  function bodyEditor(ctx: () => VariableContext): HTMLElement {
    const request = {
      id: REQ,
      name: 'Create',
      method: 'POST',
      url: 'https://api.x/items',
      params: [],
      path_params: [],
      headers: [],
      disabled_auto_headers: [],
      body: { type: 'raw', lang: 'json', text: DOC },
      auth: { type: 'inherit' },
      settings: {},
    };
    mockCommands({
      request_get: () => ({ request, dirty: false, conflict: null }),
      vars_context: () => ctx(),
    });
    return render(BodyEditor, { id: REQ }).container;
  }

  it('ac21_e_body_editor_marks_leak_span', async () => {
    const container = bodyEditor(() => LEAK_CTX);
    await waitFor(() => expect(coveredText(container, 'cm-template-leak')).toBe(AKIA));
  });

  it('ac21_e_leak_mark_follows_context_update', async () => {
    let ctx: VariableContext = CTX;
    const container = bodyEditor(() => ctx);
    await waitFor(() => expect(container.querySelector('.cm-line')).not.toBeNull());
    await waitFor(() => expect(calls('vars_context').length).toBeGreaterThan(0));
    expect(container.querySelectorAll('.cm-template-leak')).toHaveLength(0);
    ctx = { ...LEAK_CTX, revision: CTX.revision + 1 };
    await emitEvent('workspace://changed', { vars_revision: ctx.revision });
    await waitFor(() => expect(coveredText(container, 'cm-template-leak')).toBe(AKIA));
  });
});
