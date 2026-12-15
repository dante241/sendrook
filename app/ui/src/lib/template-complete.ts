// Suggestions for the name after an open `{{`, shared by the body editor (CodeMirror) and native text
// inputs such as the URL bar.

import type { VariableContext } from './bindings';
import { t } from './i18n';

const DYNAMIC = ['$uuid', '$timestamp', '$randomInt'];

export interface TemplateSuggestion {
  label: string;
  /** Text that replaces the typed part (`from` to the caret), closing the token when it is complete. */
  apply: string;
  type: 'variable' | 'function' | 'namespace' | 'class';
  /** The variable's value, or a note in its place for a secret or prompted variable. */
  detail?: string;
}

export interface TemplateSuggestions {
  /** Offset in `before` where the typed name starts. */
  from: number;
  options: TemplateSuggestion[];
  /** Matches the typed name while these options stay valid. */
  validFor: RegExp;
}

/**
 * The suggestions at a caret with `before` the text before it on its line and `after` the text right
 * after it; `null` when the caret is not inside an open `{{`.
 */
export function templateSuggestions(before: string, after: string, ctx: VariableContext | null): TemplateSuggestions | null {
  // Inside `response("…`: the request names the engine can resolve, closed with `")`.
  const target = /\{\{\s*response\(\s*"([^"{}]*)$/.exec(before);
  if (target) {
    const close = after.startsWith('")') ? '' : '")';
    return {
      from: before.length - target[1].length,
      options: (ctx?.requests ?? []).map((name) => ({ label: name, apply: name + close, type: 'class' })),
      validFor: /^[^"{}]*$/,
    };
  }
  const open = /\{\{\s*([^{}\s]*)$/.exec(before);
  if (!open) return null;
  const close = after.startsWith('}}') ? '' : '}}';
  const closed = (label: string, type: TemplateSuggestion['type'], detail?: string): TemplateSuggestion => ({
    label,
    apply: label + close,
    type,
    detail,
  });
  return {
    from: before.length - open[1].length,
    options: [
      ...(ctx?.variables ?? []).map((v) =>
        closed(
          v.name,
          'variable',
          v.secret ? t('template-secret-hint', { name: v.name }) : v.prompt ? t('template-prompt-hint') : (v.value ?? undefined),
        ),
      ),
      ...DYNAMIC.map((name) => closed(name, 'function')),
      // Template functions of the enabled plugins, named without the `$`.
      ...(ctx?.functions ?? []).map((name) => closed(`$${name}`, 'function')),
      // These continue with a name or a path, so they stay open.
      { label: 'process.env.', apply: 'process.env.', type: 'namespace' },
      { label: 'response("', apply: 'response("', type: 'function' },
    ],
    validFor: /^[^{}\s]*$/,
  };
}

/** The options matching `typed` (case-insensitive): those starting with it first, then those containing it. */
export function filterSuggestions(options: TemplateSuggestion[], typed: string): TemplateSuggestion[] {
  const q = typed.toLowerCase();
  const starts = options.filter((o) => o.label.toLowerCase().startsWith(q));
  const contains = options.filter((o) => !o.label.toLowerCase().startsWith(q) && o.label.toLowerCase().includes(q));
  return [...starts, ...contains];
}
