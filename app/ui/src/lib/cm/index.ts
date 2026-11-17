// CodeMirror 6 factory for the body editor.

import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json, jsonParseLinter } from '@codemirror/lang-json';
import { xml } from '@codemirror/lang-xml';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { linter, lintGutter } from '@codemirror/lint';
import { EditorState, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { tags } from '@lezer/highlight';
import { basicSetup } from 'codemirror';
import type { RawLang } from '../bindings';
import { tokenizeTemplate } from '../template-tokens';

/**
 * JSON syntax lint that reads each `{{…}}` as a value: tokens become same-length placeholders before
 * parsing, so `{"n": {{num}}}` passes and error positions still point into the real text.
 */
const jsonTemplateLinter = linter(
  (view) => {
    const doc = view.state.doc.toString();
    let text = '';
    let at = 0;
    for (const token of tokenizeTemplate(doc)) {
      text += doc.slice(at, token.start) + '0'.padEnd(token.end - token.start);
      at = token.end;
    }
    text += doc.slice(at);
    // `jsonParseLinter` only reads `view.state`.
    return jsonParseLinter()({ state: EditorState.create({ doc: text }) } as EditorView);
  },
  { delay: 250 },
);

/** Highlighting (and, for JSON, syntax lint) of `lang`. */
export function languageFor(lang: RawLang): Extension {
  switch (lang) {
    case 'json':
      return [json(), jsonTemplateLinter, lintGutter()];
    case 'xml':
      return xml();
    case 'html':
      return html();
    case 'javascript':
      return javascript();
    case 'text':
      return [];
  }
}

/**
 * Colours and font come from the design tokens and settings variables, so theme/font/size changes apply live.
 * Theme rules share the specificity of CodeMirror's `&light`/`&dark` base rules and load after them, so the
 * tooltip, search panel and bracket rules below win in both colour schemes.
 */
const theme = EditorView.theme({
  '&': {
    height: '100%',
    fontSize: 'var(--editor-font-size)',
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-bg)',
  },
  '.cm-scroller': { fontFamily: 'var(--editor-font)', lineHeight: 'var(--line-height-code)' },
  '.cm-gutters': {
    backgroundColor: 'var(--color-surface)',
    color: 'var(--color-text-muted)',
    borderInlineEnd: 'var(--border-width) solid var(--color-border)',
  },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--color-surface-2)' },
  '&.cm-focused': {
    outline: 'calc(var(--border-width) * 2) solid var(--color-focus-ring)',
    outlineOffset: 'calc(var(--border-width) * -2)',
  },
  '&.cm-focused .cm-cursor': { borderLeftColor: 'var(--color-text)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': {
    backgroundColor: 'var(--color-selection)',
  },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': {
    backgroundColor: 'var(--color-selection)',
    outline: 'var(--border-width) solid var(--color-border-strong)',
  },
  '.cm-nonmatchingBracket, &.cm-focused .cm-nonmatchingBracket': {
    color: 'var(--color-danger)',
    backgroundColor: 'transparent',
  },
  '.cm-searchMatch': { backgroundColor: 'var(--color-search)' },
  '.cm-searchMatch.cm-searchMatch-selected, .cm-searchMatch-selected': {
    backgroundColor: 'var(--color-search-current)',
  },
  '.cm-tooltip': {
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-surface)',
    border: 'var(--border-width) solid var(--color-border-strong)',
    borderRadius: 'var(--radius-md)',
    boxShadow: 'var(--shadow-popover)',
    fontFamily: 'var(--font-ui)',
    fontSize: 'var(--font-size-small)',
  },
  '.cm-tooltip-section:not(:first-child)': { borderTop: 'var(--border-width) solid var(--color-border)' },
  '.cm-tooltip-lint': { overflow: 'hidden' },
  '.cm-diagnostic': {
    padding: 'var(--space-1) var(--space-2)',
    color: 'var(--color-text)',
  },
  '.cm-diagnostic-error': { borderLeft: 'calc(var(--border-width) * 3) solid var(--color-danger)' },
  '.cm-diagnostic-warning, .cm-diagnostic-info, .cm-diagnostic-hint': {
    borderLeft: 'calc(var(--border-width) * 3) solid var(--color-border-strong)',
  },
  '.cm-diagnosticSource': { color: 'var(--color-text-muted)', opacity: '1' },
  '.cm-panels': {
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-surface)',
    fontFamily: 'var(--font-ui)',
  },
  '.cm-panels-top': { borderBottom: 'var(--border-width) solid var(--color-border)' },
  '.cm-panels-bottom': { borderTop: 'var(--border-width) solid var(--color-border)' },
  '.cm-panel.cm-search': { padding: 'var(--space-1) var(--space-2)' },
  '.cm-panel.cm-search label': { fontSize: 'var(--font-size-small)' },
  '.cm-panel.cm-search [name=close]': { color: 'var(--color-text-muted)' },
  '.cm-textfield': {
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-bg)',
    border: 'var(--border-width) solid var(--color-border-strong)',
    borderRadius: 'var(--radius-sm)',
    padding: 'var(--space-1) var(--space-2)',
    fontFamily: 'var(--font-ui)',
    fontSize: 'var(--font-size-small)',
  },
  '.cm-button': {
    color: 'var(--color-text)',
    backgroundColor: 'var(--color-surface-2)',
    backgroundImage: 'none',
    border: 'var(--border-width) solid var(--color-border-strong)',
    borderRadius: 'var(--radius-sm)',
    padding: 'var(--space-1) var(--space-2)',
    fontFamily: 'var(--font-ui)',
    fontSize: 'var(--font-size-small)',
  },
  '.cm-button:active': { backgroundColor: 'var(--color-bg)', backgroundImage: 'none' },
});

/** Syntax colours, one `--color-syntax-*` token per role; sub-tags (e.g. control keywords) inherit their parent. */
export const syntaxHighlightStyle: HighlightStyle = HighlightStyle.define([
  { tag: tags.propertyName, color: 'var(--color-syntax-key)' },
  { tag: [tags.string, tags.regexp], color: 'var(--color-syntax-string)' },
  { tag: tags.number, color: 'var(--color-syntax-number)' },
  { tag: tags.bool, color: 'var(--color-syntax-boolean)' },
  { tag: tags.null, color: 'var(--color-syntax-null)' },
  { tag: [tags.keyword, tags.operatorKeyword], color: 'var(--color-syntax-keyword)' },
  { tag: tags.comment, color: 'var(--color-syntax-comment)' },
  { tag: tags.punctuation, color: 'var(--color-syntax-punctuation)' },
  { tag: tags.tagName, color: 'var(--color-syntax-tag)' },
  { tag: tags.attributeName, color: 'var(--color-syntax-attribute)' },
  { tag: tags.invalid, color: 'var(--color-syntax-invalid)' },
]);

export interface EditorOptions {
  parent: HTMLElement;
  doc: string;
  lang: RawLang;
  readOnly?: boolean;
  wrap?: boolean;
  /** Called with the whole text after each edit. */
  onChange?: (doc: string) => void;
  /** Extra extensions (keymaps, search highlighting, …). */
  extensions?: Extension[];
}

export function createEditor(o: EditorOptions): EditorView {
  const onChange = o.onChange;
  return new EditorView({
    parent: o.parent,
    state: EditorState.create({
      doc: o.doc,
      extensions: [
        basicSetup,
        theme,
        syntaxHighlighting(syntaxHighlightStyle),
        languageFor(o.lang),
        o.wrap ? EditorView.lineWrapping : [],
        EditorState.readOnly.of(Boolean(o.readOnly)),
        onChange ? EditorView.updateListener.of((u) => u.docChanged && onChange(u.state.doc.toString())) : [],
        o.extensions ?? [],
      ],
    }),
  });
}
