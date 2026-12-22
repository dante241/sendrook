// Colours of the CodeMirror editor as mounted: syntax highlighting and the editor theme take their
// colours only from the code tokens and the editor's surface, text, separator, find, selection, focus
// and error tokens of tokens.css.

import type { EditorView } from '@codemirror/view';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { RawLang } from '../bindings';
import { parseColor } from '../styles/color';
import { createEditor } from './index';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Vitest blanks CSS imports (even `?raw`), so the token sheet is read from disk.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const tokens = fs.readFileSync(here.replace(/cm\/[^/]+$/, 'styles/tokens.css'), 'utf8');

/** Set on `<html>` at runtime from the user's settings, not declared in tokens.css. */
const RUNTIME_VARIABLES = new Set(['--editor-font', '--editor-font-size', '--ui-zoom']);
/** Colour tokens the editor may use besides the code colours `--c-*`. */
const EDITOR_COLOURS = new Set([
  '--bg',
  '--bg-2',
  '--fg',
  '--fg-2',
  '--sep',
  '--find',
  '--find-current',
  '--accent-tint',
  '--focus',
  '--err',
  // The spec editor's problem rows and line-number markers.
  '--warn', '--warn-soft', '--err-soft',
  // The selected completion row, coloured as a selected kit menu row.
  '--accent',
  '--fg-on-accent',
]);

/** One document per language, touching keys, strings, numbers, literals, keywords, comments, tags and attributes. */
const SAMPLES: Array<[RawLang, string]> = [
  ['json', '{"key": "text", "n": 1.5, "ok": true, "none": null, "list": [1, 2]}'],
  ['javascript', '// note\nconst re = /a+/;\nif (re) { return "s" + 2 + true; }'],
  ['html', '<!-- note -->\n<div class="a" id=\'b\'>text</div>'],
  ['xml', '<?xml version="1.0"?>\n<item kind="a"><!-- note --><name>x</name></item>'],
];

const root = document.documentElement;
let sheet: HTMLStyleElement;
const views: EditorView[] = [];

beforeEach(() => {
  sheet = document.createElement('style');
  sheet.textContent = tokens;
  document.head.append(sheet);
});

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  sheet.remove();
  document.body.innerHTML = '';
});

function editor(lang: RawLang, doc: string): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  const view = createEditor({ parent, doc, lang });
  views.push(view);
  return view;
}

/** Style rules the editor mounted (every sheet but the token sheet), including constructed sheets. */
function editorRules(): CSSStyleRule[] {
  const sheets = [...Array.from(document.styleSheets), ...(document.adoptedStyleSheets ?? [])].filter(
    (s) => s.ownerNode !== sheet,
  );
  return sheets.flatMap((s) =>
    Array.from(s.cssRules).filter((rule): rule is CSSStyleRule => 'selectorText' in rule),
  );
}

const referenced = (text: string) => [...text.matchAll(/var\(\s*(--[\w-]+)/g)].map((m) => m[1]);

/**
 * Value of custom property `name` on `el` after the cascade, with every `var(--x)` replaced by the value of `--x`.
 * The substitution is done here, so the result does not depend on whether the DOM already substitutes var().
 */
function tokenValue(el: Element, name: string, seen: string[] = []): string {
  if (seen.includes(name)) throw new Error(`${name}: alias cycle`);
  const raw = getComputedStyle(el).getPropertyValue(name).trim();
  return raw.replace(/var\(\s*(--[\w-]+)\s*\)/g, (_, ref: string) => tokenValue(el, ref, [...seen, name]));
}

/** Whether `name` is declared in tokens.css with a colour value (after its aliases). */
function isColourToken(name: string): boolean {
  return parseColor(tokenValue(root, name)) !== null;
}
const isDeclared = (name: string) =>
  RUNTIME_VARIABLES.has(name) || getComputedStyle(root).getPropertyValue(name).trim() !== '';

/** The `color` of every highlighted span in the editors' content, by the class rule that paints it. */
function highlightColours(views: EditorView[]): string[] {
  const byClass = new Map<string, string>();
  for (const rule of editorRules()) {
    const only = /^\.([^\s.,:>+~[\]()]+)$/.exec(rule.selectorText.trim());
    const color = rule.style.getPropertyValue('color');
    if (only && color) byClass.set(only[1], color.trim());
  }
  const spans = views.flatMap((v) => Array.from(v.dom.querySelectorAll('.cm-content span')));
  return spans.flatMap((span) =>
    Array.from(span.classList).flatMap((name) => (byClass.has(name) ? [byClass.get(name) as string] : [])),
  );
}

describe('syntax highlighting', () => {
  it('colours every highlighted span with a code token or the error colour', async () => {
    const mounted = SAMPLES.map(([lang, doc]) => editor(lang, doc));
    await expect.poll(() => highlightColours(mounted).length).toBeGreaterThan(0);
    const colours = [...new Set(highlightColours(mounted))];
    expect(colours.filter((c) => !/^var\(--(c-[\w-]+|err)\)$/.test(c))).toEqual([]);
  });

  it('every colour it uses is declared in tokens.css', async () => {
    const mounted = SAMPLES.map(([lang, doc]) => editor(lang, doc));
    await expect.poll(() => highlightColours(mounted).length).toBeGreaterThan(0);
    const names = [...new Set(highlightColours(mounted).flatMap(referenced))];
    expect(names.filter((n) => !isColourToken(n))).toEqual([]);
  });
});

describe('editor theme', () => {
  it('references only tokens declared in tokens.css or set from the settings', () => {
    for (const [lang, doc] of SAMPLES) editor(lang, doc);
    const names = new Set(editorRules().flatMap((rule) => referenced(rule.cssText)));
    expect(names.size).toBeGreaterThan(0);
    expect([...names].filter((n) => !isDeclared(n))).toEqual([]);
  });

  it('takes its colours only from the code, surface, text, separator, find, selection, focus and error tokens', () => {
    for (const [lang, doc] of SAMPLES) editor(lang, doc);
    const names = new Set(editorRules().flatMap((rule) => referenced(rule.cssText)));
    const colours = [...names].filter(isColourToken);
    expect(colours.length).toBeGreaterThan(0);
    expect(colours.filter((n) => !n.startsWith('--c-') && !EDITOR_COLOURS.has(n))).toEqual([]);
  });
});
