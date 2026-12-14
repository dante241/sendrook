// CodeMirror 6 factory for the body editor.

import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { json, jsonParseLinter } from '@codemirror/lang-json';
import { xml } from '@codemirror/lang-xml';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { linter, lintGutter } from '@codemirror/lint';
import { EditorState, Prec, type Extension } from '@codemirror/state';
import { EditorView, tooltips } from '@codemirror/view';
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
      // The lint gutter goes first, in the margin left of the line numbers.
      return [json(), jsonTemplateLinter, Prec.highest(lintGutter())];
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
  // The editor itself, not the tooltip container on the body that carries the same theme classes.
  '&.cm-editor': {
    height: '100%',
    fontSize: 'var(--editor-font-size)',
    color: 'var(--fg)',
    backgroundColor: 'var(--bg)',
  },
  '.cm-scroller': { fontFamily: 'var(--editor-font)', lineHeight: 'var(--lh-editor)' },
  // The mockup's code view: numbers right-aligned in a margin, text a fixed step after them, no rule between.
  '.cm-gutters': {
    backgroundColor: 'var(--bg)',
    color: 'var(--c-dim)',
    border: 'none',
  },
  '.cm-gutter-lint': { width: 'var(--s3)' },
  '.cm-gutter-lint .cm-gutterElement': { padding: '0' },
  '.cm-lineNumbers .cm-gutterElement': { minWidth: 'calc(var(--s1) * 3.5)', padding: '0' },
  '.cm-foldGutter': { width: 'calc(var(--s1) * 3.5)' },
  // Fold arrows show while the pointer is over the gutter.
  '.cm-foldGutter .cm-gutterElement': { opacity: '0', transition: 'opacity var(--fast) var(--ease)' },
  '.cm-gutters:hover .cm-foldGutter .cm-gutterElement': { opacity: '1' },
  '.cm-line': { paddingInlineStart: '0' },
  '.cm-line .template-token': { padding: '0 calc(var(--s1) * 0.75)' },
  '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: 'var(--bg-2)' },
  // The spec editor's problems: the whole row (gutters and text) tinted, the line number's marker in the
  // problem's colour. After the active line, so a problem row keeps its tint under the cursor.
  '.cm-spec-line-warning': { backgroundColor: 'var(--warn-soft)' },
  '.cm-spec-line-error': { backgroundColor: 'var(--err-soft)' },
  // Clickable without a pointer cursor (the kit uses none): the marker underlines under the pointer.
  '.cm-spec-marker': { whiteSpace: 'nowrap' },
  '.cm-spec-marker:hover': { textDecoration: 'underline' },
  '.cm-spec-marker-warning': { color: 'var(--warn)' },
  '.cm-spec-marker-error': { color: 'var(--err)' },
  // The spec editor (`cm-spec`, lib/cm/spec.ts) follows the API Design artboard's code view: line numbers in a
  // fixed column whose problem markers (`● 14`) run on into the fold column, a problem row tinted across both
  // columns, the text one step lower, problems shown by the row tint and marker instead of squiggles, and the
  // cursor's line marked only while the editor has focus.
  '&.cm-spec .cm-content': { padding: 'calc(var(--s1) * 1.5) 0' },
  '&.cm-spec .cm-lineNumbers': { width: 'calc(var(--s1) * 6.5)', overflow: 'visible' },
  '&.cm-spec .cm-foldGutter .cm-gutterElement': { opacity: '1' },
  '&.cm-spec .cm-foldGutter .cm-gutterElement > *': { opacity: '0', transition: 'opacity var(--fast) var(--ease)' },
  '&.cm-spec .cm-gutters:hover .cm-foldGutter .cm-gutterElement > *': { opacity: '1' },
  '&.cm-spec .cm-lintRange': { backgroundImage: 'none' },
  '&.cm-spec:not(.cm-focused) .cm-activeLine:not(.cm-spec-line-warning, .cm-spec-line-error), &.cm-spec:not(.cm-focused) .cm-activeLineGutter:not(.cm-spec-line-warning, .cm-spec-line-error)':
    { backgroundColor: 'transparent' },
  '&.cm-focused': {
    outline: 'calc(var(--hairline) * 2) solid var(--focus)',
    outlineOffset: 'calc(var(--hairline) * -2)',
  },
  '&.cm-focused .cm-cursor': { borderLeftColor: 'var(--fg)' },
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': {
    backgroundColor: 'var(--accent-tint)',
  },
  '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': {
    backgroundColor: 'var(--accent-tint)',
    outline: 'var(--hairline) solid var(--fg-2)',
  },
  '.cm-nonmatchingBracket, &.cm-focused .cm-nonmatchingBracket': {
    color: 'var(--err)',
    backgroundColor: 'transparent',
  },
  '.cm-searchMatch': { backgroundColor: 'var(--find)' },
  '.cm-searchMatch.cm-searchMatch-selected, .cm-searchMatch-selected': {
    backgroundColor: 'var(--find-current)',
  },
  '.cm-tooltip': {
    color: 'var(--fg)',
    backgroundColor: 'var(--bg-2)',
    border: 'var(--hairline) solid var(--sep)',
    borderRadius: 'var(--r-sm)',
    boxShadow: 'var(--sh-pop)',
    fontFamily: 'var(--font)',
    fontSize: 'var(--fs-small)',
  },
  '.cm-tooltip-section:not(:first-child)': { borderTop: 'var(--hairline) solid var(--sep)' },
  // Completion reads as a kit menu: rounded card and rows, the chosen row in the accent colour.
  '.cm-tooltip.cm-tooltip-autocomplete': {
    padding: 'calc(var(--s1) * 1.25)',
    borderRadius: 'var(--r-card)',
    fontSize: 'var(--fs-chrome)',
  },
  '.cm-tooltip.cm-tooltip-autocomplete > ul': {
    fontFamily: 'var(--editor-font)',
    maxHeight: 'calc(var(--s8) * 8)',
  },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li': {
    display: 'flex',
    alignItems: 'center',
    gap: 'var(--s2)',
    height: 'var(--h-md)',
    padding: '0 calc(var(--s1) * 2.5)',
    borderRadius: 'var(--r-inset)',
  },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]': {
    color: 'var(--fg-on-accent)',
    backgroundColor: 'var(--accent)',
  },
  '.cm-completionIcon': { display: 'none' },
  '.cm-completionLabel': { overflow: 'hidden', textOverflow: 'ellipsis' },
  '.cm-completionMatchedText': { textDecoration: 'none', fontWeight: 'var(--fw-semibold)' },
  '.cm-completionDetail': {
    marginInlineStart: 'auto',
    paddingInlineStart: 'var(--s6)',
    fontStyle: 'normal',
    color: 'var(--fg-2)',
  },
  '.cm-tooltip-autocomplete > ul > li[aria-selected] .cm-completionDetail': { color: 'var(--fg-on-accent)' },
  '.cm-tooltip-lint': { overflow: 'hidden' },
  '.cm-diagnostic': {
    padding: 'var(--s05) var(--s1)',
    color: 'var(--fg)',
  },
  '.cm-diagnostic-error': { borderLeft: 'calc(var(--hairline) * 3) solid var(--err)' },
  '.cm-diagnostic-warning, .cm-diagnostic-info, .cm-diagnostic-hint': {
    borderLeft: 'calc(var(--hairline) * 3) solid var(--fg-2)',
  },
  '.cm-diagnosticSource': { color: 'var(--fg-2)', opacity: '1' },
  '.cm-panels': {
    color: 'var(--fg)',
    backgroundColor: 'var(--bg-2)',
    fontFamily: 'var(--font)',
  },
  '.cm-panels-top': { borderBottom: 'var(--hairline) solid var(--sep)' },
  '.cm-panels-bottom': { borderTop: 'var(--hairline) solid var(--sep)' },
  '.cm-panel.cm-search': { padding: 'var(--s05) var(--s1)' },
  '.cm-panel.cm-search label': { fontSize: 'var(--fs-small)' },
  '.cm-panel.cm-search [name=close]': { color: 'var(--fg-2)' },
  '.cm-textfield': {
    color: 'var(--fg)',
    backgroundColor: 'var(--bg)',
    border: 'var(--hairline) solid var(--fg-2)',
    borderRadius: 'var(--r-xs)',
    padding: 'var(--s05) var(--s1)',
    fontFamily: 'var(--font)',
    fontSize: 'var(--fs-small)',
  },
  '.cm-button': {
    color: 'var(--fg)',
    backgroundColor: 'var(--bg-2)',
    backgroundImage: 'none',
    border: 'var(--hairline) solid var(--fg-2)',
    borderRadius: 'var(--r-xs)',
    padding: 'var(--s05) var(--s1)',
    fontFamily: 'var(--font)',
    fontSize: 'var(--fs-small)',
  },
  '.cm-button:active': { backgroundColor: 'var(--bg)', backgroundImage: 'none' },
});

/** Syntax colours, one code token `--c-*` per role (invalid code takes the error colour through `--c-invalid`); sub-tags (e.g. control keywords) inherit their parent. */
export const syntaxHighlightStyle: HighlightStyle = HighlightStyle.define([
  { tag: tags.propertyName, color: 'var(--c-key)' },
  { tag: [tags.string, tags.regexp], color: 'var(--c-str)' },
  { tag: tags.number, color: 'var(--c-num)' },
  { tag: tags.bool, color: 'var(--c-bool)' },
  { tag: tags.null, color: 'var(--c-null)' },
  { tag: [tags.keyword, tags.operatorKeyword], color: 'var(--c-kw)' },
  { tag: tags.comment, color: 'var(--c-comment)' },
  { tag: tags.punctuation, color: 'var(--c-punct)' },
  { tag: tags.tagName, color: 'var(--c-tag)' },
  { tag: tags.attributeName, color: 'var(--c-attr)' },
  { tag: tags.invalid, color: 'var(--c-invalid)' },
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
  /** Syntax colours (`syntaxHighlightStyle` when not given). */
  highlight?: HighlightStyle;
}

export function createEditor(o: EditorOptions): EditorView {
  const onChange = o.onChange;
  return new EditorView({
    parent: o.parent,
    state: EditorState.create({
      doc: o.doc,
      extensions: [
        basicSetup,
        // Tooltips (completion, lint, hover) live on the body: the editor's hosts clip their overflow, and
        // WebKit places them absolutely inside the editor, so a host would cut the list off.
        tooltips({ parent: document.body }),
        theme,
        syntaxHighlighting(o.highlight ?? syntaxHighlightStyle),
        languageFor(o.lang),
        o.wrap ? EditorView.lineWrapping : [],
        EditorState.readOnly.of(Boolean(o.readOnly)),
        onChange ? EditorView.updateListener.of((u) => u.docChanged && onChange(u.state.doc.toString())) : [],
        o.extensions ?? [],
      ],
    }),
  });
}
