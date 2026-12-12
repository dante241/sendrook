// Editing support for pre-request and post-response scripts: completion of the `pm.*` scripting API.
// The UI never runs or parses a script; the engine does (the text is only shown and edited here).

import { autocompletion, type Completion, type CompletionSource } from '@codemirror/autocomplete';
import { EditorState, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

/** Members of `pm` the engine provides, offered after `pm.`. */
const PM: readonly Completion[] = [
  { label: 'environment', type: 'variable', detail: 'pm.environment' },
  { label: 'variables', type: 'variable', detail: 'pm.variables' },
  { label: 'collectionVariables', type: 'variable', detail: 'pm.collectionVariables' },
  { label: 'globals', type: 'variable', detail: 'pm.globals' },
  { label: 'request', type: 'variable', detail: 'pm.request' },
  { label: 'response', type: 'variable', detail: 'pm.response' },
  { label: 'info', type: 'variable', detail: 'pm.info' },
  { label: 'test', type: 'method', detail: 'pm.test(name, fn)' },
  { label: 'expect', type: 'method', detail: 'pm.expect(value)' },
  { label: 'sendRequest', type: 'method', detail: 'pm.sendRequest(req, cb)' },
];

const pmCompletions: CompletionSource = (c) => {
  const word = c.matchBefore(/(?<![\w$.])pm\.\w*$/);
  if (!word) return null;
  return { from: word.from + 3, options: PM, validFor: /^\w*$/ };
};

/** A script has no lint gutter: the same margin keeps its numbers and text where the body editor has them. */
const gutterMargin = EditorView.theme({ '.cm-gutters': { paddingInlineStart: 'var(--s3)' } });

/** Completion of `pm.` members; the JavaScript language itself comes from the editor's language. */
export function scriptExtensions(): Extension[] {
  return [autocompletion(), EditorState.languageData.of(() => [{ autocomplete: pmCompletions }]), gutterMargin];
}
