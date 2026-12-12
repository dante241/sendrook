// Every user-visible string in a component comes from Fluent: no letters in template text or in the
// text attributes below, whether written plainly or as a string literal in braces.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';

const components = import.meta.glob('/src/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

const TEXT_ATTRIBUTES = new Set(['title', 'placeholder', 'aria-label', 'alt', 'label']);
const LETTER = /\p{L}/u;

type Node = { type?: string; [key: string]: unknown };

function literalText(node: Node): string | null {
  if (node.type === 'Text') return String(node.data);
  if (node.type === 'ExpressionTag') {
    const expr = node.expression as Node;
    if (expr.type === 'Literal' && typeof expr.value === 'string') return expr.value;
    if (expr.type === 'TemplateLiteral' && (expr.expressions as unknown[]).length === 0) {
      return (expr.quasis as { value: { cooked: string } }[]).map((q) => q.value.cooked).join('');
    }
  }
  return null;
}

/** Hard-coded visible text of one component, as `line: text` entries. */
function violations(source: string): string[] {
  const found: string[] = [];
  const line = (node: Node) => source.slice(0, Number(node.start)).split('\n').length;
  const report = (node: Node, what: string) => {
    const text = literalText(node);
    if (text !== null && LETTER.test(text)) found.push(`${line(node)}: ${what}${JSON.stringify(text.trim())}`);
  };

  const walk = (value: unknown): void => {
    if (Array.isArray(value)) {
      value.forEach(walk);
      return;
    }
    if (!value || typeof value !== 'object') return;
    const node = value as Node;
    if (node.type === 'Text' || node.type === 'ExpressionTag') report(node, '');
    for (const [key, child] of Object.entries(node)) {
      if (key === 'attributes') {
        for (const attr of child as Node[]) {
          if (attr.type !== 'Attribute' || !TEXT_ATTRIBUTES.has(String(attr.name))) continue;
          const parts = Array.isArray(attr.value) ? attr.value : [attr.value];
          for (const part of parts as Node[]) if (part && typeof part === 'object') report(part, `${attr.name}=`);
        }
      } else if (key !== 'expression' && key !== 'metadata') {
        walk(child);
      }
    }
  };
  walk(parse(source, { modern: true }).fragment);
  return found;
}

describe('no hard-coded UI text', () => {
  it('finds literal text and text attributes, ignoring translated ones', () => {
    const sample = [
      '<p>Hello</p>',
      '<p>{"Inline"}</p>',
      '<button title="Close">{t("x")}</button>',
      '<input placeholder={`Type here`} aria-label={t("y")} />',
      '<span class="cell">{name} · 42</span>',
    ].join('\n');
    expect(violations(sample)).toEqual(['1: "Hello"', '2: "Inline"', '3: title="Close"', '4: placeholder="Type here"']);
  });

  it('covers the workspace trust UI', () => {
    const trustUi = [
      '/src/lib/components/trust/TrustAlert.svelte',
      '/src/lib/components/workspace/Welcome.svelte',
      '/src/lib/components/workspace/WorkspaceSwitcher.svelte',
      '/src/lib/components/workspaces/WorkspaceDetail.svelte',
      '/src/WorkspacesWindow.svelte',
    ];
    for (const path of trustUi) {
      expect(components[path], `${path} is scanned`).toBeDefined();
      expect(violations(components[path]), path).toEqual([]);
    }
  });

  it('components contain no hard-coded visible text', () => {
    expect(Object.keys(components).length).toBeGreaterThan(0);
    const all = Object.entries(components).flatMap(([path, source]) => violations(source).map((v) => `${path}:${v}`));
    expect(all).toEqual([]);
  });
});
