// `{{…}}` highlighting, hover text and completion in CodeMirror. Display only: values and warnings
// come from the engine's `vars_context` and nothing is interpolated here.

import type { Completion, CompletionSource } from '@codemirror/autocomplete';
import { EditorState, RangeSetBuilder, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import type { TemplateField, TemplateIssue, VariableContext } from '../bindings';
import { t, tCode } from '../i18n';
import { tokenizeTemplate, type TemplateToken } from '../template-tokens';

export type TemplateState = 'defined' | 'undefined' | 'dynamic' | 'env' | 'response';

function sameField(a: TemplateField, b: TemplateField): boolean {
  if (a.type !== b.type) return false;
  if (!('index' in a) || !('index' in b)) return true;
  return a.index === b.index && a.part === b.part;
}

/** How the engine names `token` in a warning. */
function issueName(token: TemplateToken): string {
  return token.kind === 'env' ? `process.env.${token.name}` : token.name;
}

/**
 * Whether `name` can be the subject of a warning on `token`: the token itself or, for a variable,
 * anything its value reaches, since the engine reports nested problems on the token in the field.
 */
function reaches(token: TemplateToken, name: string, ctx: VariableContext): boolean {
  const seen = new Set<string>();
  const pending = [token];
  for (let t = pending.pop(); t; t = pending.pop()) {
    if (issueName(t) === name) return true;
    if (t.kind !== 'variable' || seen.has(t.name)) continue;
    seen.add(t.name);
    const value = ctx.variables.find((v) => v.name === t.name)?.value;
    if (value) pending.push(...tokenizeTemplate(value));
  }
  return false;
}

/**
 * The engine's warning on exactly this token of `field`, if any. The context can be older than the
 * text being typed, so a warning naming something this token does not use belongs to other text.
 */
export function tokenIssue(
  token: TemplateToken,
  ctx: VariableContext | null,
  field: TemplateField | null,
): TemplateIssue | undefined {
  if (!ctx || !field) return undefined;
  return ctx.issues.find((i) => {
    if (i.start !== token.start || i.end !== token.end || !sameField(i.field, field)) return false;
    const name = i.diagnostic.args?.name;
    return name === undefined || reaches(token, name, ctx);
  });
}

/**
 * How a token shows. A token the engine warns about (undefined, unknown dynamic, recursion, malformed
 * `response(...)`) is a problem; otherwise the kind decides, and a variable missing from the context
 * is undefined (the only test while the engine has not analysed the text being typed).
 */
export function classifyToken(
  token: TemplateToken,
  ctx: VariableContext | null,
  field: TemplateField | null = null,
): TemplateState {
  if (tokenIssue(token, ctx, field)) return 'undefined';
  switch (token.kind) {
    case 'dynamic':
      return 'dynamic';
    case 'env':
      return 'env';
    case 'response':
      return 'response';
    case 'invalid_response':
      return 'undefined';
    default:
      return ctx?.variables.some((v) => v.name === token.name) ? 'defined' : 'undefined';
  }
}

/**
 * Hover text of a token: the value of a regular variable, a hint for a prompt variable and the
 * translated reason for a problem. `process.env` values are never known to the UI.
 */
export function tokenTitle(
  token: TemplateToken,
  state: TemplateState,
  ctx: VariableContext | null,
  field: TemplateField | null = null,
): string | undefined {
  if (state === 'undefined') {
    const issue = tokenIssue(token, ctx, field);
    if (issue) return tCode(issue.diagnostic.code, issue.diagnostic.args ?? undefined);
    if (token.kind === 'invalid_response') return tCode('template.invalid_response', { name: token.name });
    return t('template-undefined', { name: token.name });
  }
  if (state !== 'defined') return undefined;
  const v = ctx?.variables.find((x) => x.name === token.name);
  if (!v) return undefined;
  return v.prompt ? t('template-prompt-hint') : (v.value ?? undefined);
}

const setContext = StateEffect.define<VariableContext | null>();

const contextField = StateField.define<VariableContext | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setContext)) value = e.value;
    return value;
  },
});

/** CodeMirror classes per state; env and response share the dynamic colour. */
const MARK_CLASS: Record<TemplateState, string> = {
  defined: 'cm-template-defined',
  undefined: 'cm-template-undefined',
  dynamic: 'cm-template-dynamic',
  env: 'cm-template-dynamic',
  response: 'cm-template-dynamic',
};

const BODY: TemplateField = { type: 'body' };

function decorations(state: EditorState): DecorationSet {
  const ctx = state.field(contextField);
  const builder = new RangeSetBuilder<Decoration>();
  for (const token of tokenizeTemplate(state.doc.toString())) {
    if (token.kind === 'invalid') continue;
    const s = classifyToken(token, ctx, BODY);
    const title = tokenTitle(token, s, ctx, BODY);
    builder.add(
      token.start,
      token.end,
      Decoration.mark({
        class: `template-token ${MARK_CLASS[s]}`,
        attributes: title === undefined ? { 'data-template-state': s } : { 'data-template-state': s, title },
      }),
    );
  }
  return builder.finish();
}

const marks = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = decorations(view.state);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.startState.field(contextField) !== u.state.field(contextField)) {
        this.decorations = decorations(u.state);
      }
    }
  },
  { decorations: (p) => p.decorations },
);

const DYNAMIC = ['$uuid', '$timestamp', '$randomInt'];

/** Completes the name after an open `{{`, replacing what was typed since it and closing the token. */
export function templateCompletions(ctx: VariableContext | null): CompletionSource {
  return (c) => {
    // Inside `response("…`: the request names the engine can resolve, closed with `")`.
    const target = c.matchBefore(/\{\{\s*response\(\s*"[^"{}]*$/);
    if (target) {
      const typed = /[^"]*$/.exec(target.text)![0];
      const close = c.state.sliceDoc(c.pos, c.pos + 2) === '")' ? '' : '")';
      const options = (ctx?.requests ?? []).map(
        (name): Completion => ({ label: name, apply: name + close, type: 'class' }),
      );
      return { from: c.pos - typed.length, to: c.pos, options, validFor: /^[^"{}]*$/ };
    }
    const open = c.matchBefore(/\{\{\s*[^{}\s]*$/);
    if (!open) return null;
    const from = c.pos - /[^{}\s]*$/.exec(open.text)![0].length;
    const close = c.state.sliceDoc(c.pos, c.pos + 2) === '}}' ? '' : '}}';
    const closed = (label: string, extra: Partial<Completion>): Completion => ({ label, apply: label + close, ...extra });
    const options: Completion[] = [
      ...(ctx?.variables ?? []).map((v) =>
        closed(v.name, { type: 'variable', detail: v.prompt ? t('template-prompt-hint') : (v.value ?? undefined) }),
      ),
      ...DYNAMIC.map((name) => closed(name, { type: 'function' })),
      // These continue with a name or a path, so they stay open.
      { label: 'process.env.', type: 'namespace' },
      { label: 'response("', type: 'function' },
    ];
    return { from, to: c.pos, options, validFor: /^[^{}\s]*$/ };
  };
}

const completionSource: CompletionSource = (c) => templateCompletions(c.state.field(contextField, false) ?? null)(c);

/** Highlighting, hover text and completion of templates against `ctx`; change it with `updateVariableContext`. */
export function variableExtensions(ctx: VariableContext | null): Extension[] {
  return [contextField.init(() => ctx), marks, EditorState.languageData.of(() => [{ autocomplete: completionSource }])];
}

/** Re-marks the editor for `ctx` in place: the document, selection and undo history stay as they are. */
export function updateVariableContext(view: EditorView, ctx: VariableContext | null): void {
  if (view.state.field(contextField, false) === undefined) return;
  view.dispatch({ effects: setContext.of(ctx) });
}
