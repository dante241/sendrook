import { cleanup, render, waitFor } from '@testing-library/svelte';
import { HighlightStyle } from '@codemirror/language';
import type { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { mockCommands } from '../../test/ipc-mock';
import BodyEditor from '../components/body/BodyEditor.svelte';
import * as cm from './index';

const REQ = '01HXHIGHR00000000000000R1';

/** The exported highlight style, read loosely so a missing export fails the test instead of the build. */
const exported = (cm as unknown as { syntaxHighlightStyle?: HighlightStyle }).syntaxHighlightStyle;

function highlightStyle(): HighlightStyle {
  expect(exported).toBeInstanceOf(HighlightStyle);
  return exported as HighlightStyle;
}

/** Class names the highlight style generates for its tags. */
function highlightClasses(): Set<string> {
  const rules = highlightStyle().module?.getRules() ?? '';
  return new Set([...rules.matchAll(/\.([^\s.,:{>+~[\]()]+)/g)].map(([, name]) => name));
}

/** Classes on the spans inside `.cm-content` of `root`. */
function contentSpanClasses(root: ParentNode): string[] {
  return Array.from(root.querySelectorAll('.cm-content span')).flatMap((span) => Array.from(span.classList));
}

/** Every CSS rule in the document, including constructed sheets. */
function documentRules(): string[] {
  const sheets = [...Array.from(document.styleSheets), ...(document.adoptedStyleSheets ?? [])];
  return sheets.flatMap((sheet) => Array.from(sheet.cssRules).map((rule) => rule.cssText));
}

const views: EditorView[] = [];

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  cleanup();
  document.body.innerHTML = '';
});

function editor(doc: string): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  const view = cm.createEditor({ parent, doc, lang: 'json' });
  views.push(view);
  return view;
}

describe('syntax highlight style', () => {
  it('is exported from the CodeMirror module', () => {
    expect(highlightStyle().specs.length).toBeGreaterThan(0);
  });

  it('takes every colour from a syntax token', () => {
    const colors = highlightStyle()
      .specs.map((spec) => spec.color)
      .filter((color) => color !== undefined);
    expect(colors.length).toBeGreaterThan(0);
    for (const color of colors) expect(color).toMatch(/^var\(--color-syntax-[a-z-]+\)$/);
  });
});

describe('editor factory', () => {
  it('highlights JSON with the exported style', async () => {
    const classes = highlightClasses();
    const view = editor('{"a":1}');
    await waitFor(() => expect(contentSpanClasses(view.dom).some((name) => classes.has(name))).toBe(true));
  });

  it('the body editor highlights a raw JSON body with the exported style', async () => {
    const classes = highlightClasses();
    const request = {
      id: REQ,
      name: 'Create',
      method: 'POST',
      url: 'https://api.x/items',
      params: [],
      path_params: [],
      headers: [],
      disabled_auto_headers: [],
      body: { type: 'raw', lang: 'json', text: '{"a":1}' },
      auth: { type: 'inherit' },
      settings: {},
    };
    mockCommands({ request_get: () => ({ request, dirty: false, conflict: null }) });
    const { container } = render(BodyEditor, { id: REQ });
    await waitFor(() => expect(contentSpanClasses(container).some((name) => classes.has(name))).toBe(true));
  });

  it('draws the focus ring token when the editor is focused', () => {
    editor('{}');
    const focused = documentRules().filter((rule) => /\.cm-focused\s*\{/.test(rule));
    expect(focused.some((rule) => rule.includes('var(--color-focus-ring)'))).toBe(true);
  });
});
