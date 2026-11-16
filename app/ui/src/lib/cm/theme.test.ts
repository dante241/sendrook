import { openSearchPanel } from '@codemirror/search';
import type { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { createEditor } from './index';

const views: EditorView[] = [];

afterEach(() => {
  for (const view of views.splice(0)) view.destroy();
  document.body.innerHTML = '';
});

function editor(doc: string): EditorView {
  const parent = document.createElement('div');
  document.body.append(parent);
  const view = createEditor({ parent, doc, lang: 'json' });
  views.push(view);
  return view;
}

/** Style rules in document order, including constructed sheets. */
function styleRules(): CSSStyleRule[] {
  const sheets = [...Array.from(document.styleSheets), ...(document.adoptedStyleSheets ?? [])];
  return sheets.flatMap((sheet) =>
    Array.from(sheet.cssRules).filter((rule): rule is CSSStyleRule => 'selectorText' in rule),
  );
}

/** Whether `selector` targets `target` inside an editor scope that `view` currently carries. */
function appliesTo(view: EditorView, selector: string, target: string): boolean {
  if (!selector.endsWith(target)) return false;
  const scope = selector.slice(0, -target.length).trim().split(/\s+/)[0] ?? '';
  const classes = scope.split('.').filter(Boolean);
  return classes.length > 0 && classes.every((name) => name === 'cm-focused' || view.dom.classList.contains(name));
}

/**
 * The value the cascade picks for `property` on `target` in `view`: every candidate rule has the same
 * specificity (editor scope class plus the element class), so the last one in document order wins.
 */
function winningValue(view: EditorView, target: string, property: string): string {
  const values = styleRules()
    .filter((rule) => rule.selectorText.split(',').some((selector) => appliesTo(view, selector.trim(), target)))
    .map((rule) => rule.style.getPropertyValue(property))
    .filter(Boolean);
  expect(values.length, `${target} ${property}`).toBeGreaterThan(0);
  return values[values.length - 1];
}

const TOKENISED: Array<[string, string]> = [
  ['.cm-tooltip', 'background-color'],
  ['.cm-tooltip', 'color'],
  ['.cm-panels', 'background-color'],
  ['.cm-panels', 'color'],
  ['.cm-textfield', 'background-color'],
  ['.cm-textfield', 'color'],
  ['.cm-button', 'background-color'],
  ['.cm-button', 'background-image'],
  ['.cm-searchMatch', 'background-color'],
  ['.cm-searchMatch-selected', 'background-color'],
  ['.cm-diagnostic-error', 'border-left'],
  ['.cm-matchingBracket', 'background-color'],
];

describe('editor chrome theme', () => {
  it('opens the search panel inside the themed panels container', () => {
    const view = editor('{"a":[1]}');
    expect(openSearchPanel(view)).toBe(true);
    expect(view.dom.querySelector('.cm-panels .cm-panel.cm-search .cm-textfield')).not.toBeNull();
    expect(view.dom.querySelector('.cm-panels .cm-panel.cm-search .cm-button')).not.toBeNull();
  });

  it.each(TOKENISED)('%s takes its %s from the design tokens over the base theme', (target, property) => {
    const view = editor('{"a":[1]}');
    openSearchPanel(view);
    const value = winningValue(view, target, property);
    if (property === 'background-image') expect(value).toBe('none');
    else expect(value).toMatch(/var\(--[\w-]+\)/);
    expect(value).not.toMatch(/#[0-9a-f]{3,8}\b|rgb|black|white|silver/i);
  });
});
