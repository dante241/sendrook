// `{{…}}` highlighting, hover text and completion in CodeMirror. Display only: values come from the
// engine's `vars_context` and nothing is interpolated here (AR-04).

import type { Completion, CompletionSource } from '@codemirror/autocomplete';
import { EditorState, RangeSetBuilder, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import type { VariableContext } from '../bindings';
import { t } from '../i18n';
import { tokenizeTemplate, type TemplateToken } from '../template-tokens';

export type TemplateState = 'defined' | 'undefined' | 'dynamic' | 'env' | 'response';

/** How a token shows: a variable is defined when the context has it; the other kinds are never "undefined". */
export function classifyToken(t: TemplateToken, ctx: VariableContext | null): TemplateState {
  switch (t.kind) {
    case 'dynamic':
      return 'dynamic';
    case 'env':
      return 'env';
    case 'response':
      return 'response';
    default:
      return ctx?.variables.some((v) => v.name === t.name) ? 'defined' : 'undefined';
  }
}

/**
 * Hover text of a token: the value of a regular variable, a hint for a prompt variable and the
 * translated reason for an undefined one. `process.env` values are never known to the UI.
 */
export function tokenTitle(token: TemplateToken, state: TemplateState, ctx: VariableContext | null): string | undefined {
  if (state === 'undefined') return t('template-undefined', { name: token.name });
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

function decorations(state: EditorState): DecorationSet {
  const ctx = state.field(contextField);
  const builder = new RangeSetBuilder<Decoration>();
  for (const token of tokenizeTemplate(state.doc.toString())) {
    if (token.kind === 'invalid') continue;
    const s = classifyToken(token, ctx);
    const title = tokenTitle(token, s, ctx);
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
