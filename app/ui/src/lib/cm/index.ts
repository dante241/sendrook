// CodeMirror 6 factory shared by the body editor and the response viewer.

import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json, jsonParseLinter } from '@codemirror/lang-json';
import { xml } from '@codemirror/lang-xml';
import { linter, lintGutter } from '@codemirror/lint';
import { EditorState, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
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

/** Colours and font come from the app's CSS variables, so theme/font/size settings apply live. */
const theme = EditorView.theme({
  '&': {
    height: '100%',
    fontSize: 'var(--editor-font-size)',
    color: 'var(--text)',
    backgroundColor: 'var(--bg)',
  },
  '.cm-scroller': { fontFamily: 'var(--editor-font)', lineHeight: '1.5' },
  '.cm-gutters': { backgroundColor: 'var(--surface)', color: 'var(--text-muted)', borderInlineEnd: '1px solid var(--border)' },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--surface-2)' },
  '&.cm-focused': { outline: 'none' },
  '&.cm-focused .cm-cursor': { borderLeftColor: 'var(--text)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': { backgroundColor: 'var(--selection)' },
});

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
        languageFor(o.lang),
        o.wrap ? EditorView.lineWrapping : [],
        EditorState.readOnly.of(Boolean(o.readOnly)),
        onChange ? EditorView.updateListener.of((u) => u.docChanged && onChange(u.state.doc.toString())) : [],
        o.extensions ?? [],
      ],
    }),
  });
}
