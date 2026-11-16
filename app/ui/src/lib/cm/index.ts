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

/** Highlighting (and, for JSON, syntax lint) of `lang`. */
export function languageFor(lang: RawLang): Extension {
  switch (lang) {
    case 'json':
      return [json(), linter(jsonParseLinter(), { delay: 250 }), lintGutter()];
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

/** Colours and font come from the design tokens and settings variables, so theme/font/size changes apply live. */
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
