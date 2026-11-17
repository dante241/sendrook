// UI consistency guard (AC-31): every surface uses the shared primitives instead of re-creating them.
// - empty / waiting / failed messages: only `common/EmptyState.svelte` styles `.note`, `.empty`, `.empty-state`
//   (`.empty` chained to another class, e.g. `.row.empty`, is a state modifier and stays allowed);
// - mode switches: only `common/Segmented.svelte` builds a toggle group. Elsewhere `aria-pressed` is for lone
//   toggles: no element may hold two or more `aria-pressed` controls (or one repeated by `{#each}`), and no
//   `role="group"` may hold one;
// - data tables: every `<table>` carries the `data-table` class;
// - secondary actions: `button.subtle`, never `button.link`.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';

const components = import.meta.glob('/src/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

const EMPTY_STATE = '/src/lib/components/common/EmptyState.svelte';
const SEGMENTED = '/src/lib/components/common/Segmented.svelte';

type Node = { type?: string; start?: number; end?: number; [key: string]: unknown };

const lineAt = (source: string, offset: number) => source.slice(0, offset).split('\n').length;

/** Static text of an attribute (`{expression}` parts dropped); `true` for a bare attribute. */
function attrText(node: Node, name: string): string | true | null {
  const attr = ((node.attributes as Node[] | undefined) ?? []).find((a) => a.type === 'Attribute' && a.name === name);
  if (!attr) return null;
  if (attr.value === true) return true;
  const parts = (Array.isArray(attr.value) ? attr.value : [attr.value]) as Node[];
  return parts.map((p) => (p.type === 'Text' ? String(p.data) : ' ')).join('');
}

function classes(node: Node): string[] {
  const text = attrText(node, 'class');
  const own = typeof text === 'string' ? text.split(/\s+/).filter(Boolean) : [];
  const directives = ((node.attributes as Node[] | undefined) ?? [])
    .filter((a) => a.type === 'ClassDirective')
    .map((a) => String(a.name));
  return [...own, ...directives];
}

const isElement = (node: Node) => node.type === 'RegularElement' || node.type === 'SvelteElement';

/**
 * Elements reached from `nodes` without entering another element, each flagged when an `{#each}` lies on the way
 * (so it renders many times).
 */
function directElements(nodes: unknown, repeated = false): { node: Node; repeated: boolean }[] {
  if (Array.isArray(nodes)) return nodes.flatMap((n) => directElements(n, repeated));
  if (!nodes || typeof nodes !== 'object') return [];
  const node = nodes as Node;
  if (isElement(node)) return [{ node, repeated }];
  const inner = repeated || node.type === 'EachBlock';
  return Object.entries(node)
    .filter(([key]) => key !== 'expression' && key !== 'metadata' && key !== 'context' && key !== 'key')
    .flatMap(([, child]) => directElements(child, inner));
}

function walkElements(value: unknown, visit: (node: Node) => void): void {
  if (Array.isArray(value)) return value.forEach((v) => walkElements(v, visit));
  if (!value || typeof value !== 'object') return;
  const node = value as Node;
  if (isElement(node)) visit(node);
  for (const [key, child] of Object.entries(node)) if (key !== 'expression' && key !== 'metadata') walkElements(child, visit);
}

/** Every class compound of a selector (`.a.b > .c` → [['a','b'], ['c']]). */
function compounds(selector: string): string[][] {
  return selector
    .replace(/:global\(([^)]*)\)/g, ' $1 ')
    .replace(/\[[^\]]*\]|\([^)]*\)/g, '')
    .split(/[\s>+~]+/)
    .map((c) => [...c.matchAll(/\.([\w-]+)/g)].map((m) => m[1]));
}

function cssSelectors(source: string, sheet: Node | null): { selector: string; line: number }[] {
  const out: { selector: string; line: number }[] = [];
  const walk = (nodes: Node[]) => {
    for (const node of nodes) {
      if (node.type === 'Rule') {
        const prelude = node.prelude as Node;
        const text = source.slice(Number(prelude.start), Number(prelude.end));
        for (const selector of text.split(',')) out.push({ selector: selector.trim(), line: lineAt(source, Number(prelude.start)) });
        walk((node.block as Node).children as Node[]);
      } else if (node.type === 'Atrule' && node.block) walk((node.block as Node).children as Node[]);
    }
  };
  if (sheet) walk(sheet.children as Node[]);
  return out;
}

/** Consistency violations of one component, as `path:line rule`. */
function violations(path: string, source: string): string[] {
  const ast = parse(source, { modern: true });
  const found: string[] = [];
  const at = (node: Node, rule: string) => found.push(`${path}:${lineAt(source, Number(node.start))} ${rule}`);

  if (path !== EMPTY_STATE) {
    for (const { selector, line } of cssSelectors(source, ast.css as unknown as Node)) {
      const hit = compounds(selector).some(
        (c) => c.includes('note') || c.includes('empty-state') || (c.includes('empty') && c.length === 1),
      );
      if (hit) found.push(`${path}:${line} styles an empty state (${selector}); use EmptyState`);
    }
  }

  walkElements(ast.fragment, (node) => {
    if (node.name === 'table' && !classes(node).includes('data-table')) at(node, '<table> without class data-table');
    if (node.name === 'button' && classes(node).includes('link')) at(node, 'button.link; use button.subtle');
    if (path === SEGMENTED) return;
    const pressed = directElements(node.fragment).filter(({ node: n }) => attrText(n, 'aria-pressed') !== null);
    if (pressed.length >= 2 || pressed.some((p) => p.repeated)) {
      at(node, 'hand-made toggle group (several aria-pressed controls); use Segmented');
    } else if (pressed.length && attrText(node, 'role') === 'group') {
      at(node, 'role="group" around an aria-pressed control; use Segmented');
    }
  });
  return found;
}

const FILE = '/src/lib/components/demo/Demo.svelte';

describe('ui consistency guard', () => {
  it('scans the app components', () => {
    expect(Object.keys(components).length).toBeGreaterThan(20);
    expect(components[EMPTY_STATE]).toBeDefined();
    expect(components[SEGMENTED]).toBeDefined();
  });

  it.each(Object.keys(components).sort())('%s uses the shared primitives', (path) => {
    expect(violations(path, components[path])).toEqual([]);
  });

  describe('flags', () => {
    it.each([
      ['.note', '<p class="note">x</p>\n<style>\n  .note { color: var(--color-text-muted); }\n</style>'],
      ['.empty', '<p class="empty">x</p>\n<style>\n  .pane .empty { color: var(--color-text-muted); }\n</style>'],
      ['.empty-state', '<p class="empty-state">x</p>\n<style>\n  :global(.empty-state) { margin: 0; }\n</style>'],
    ])('a local %s rule', (_, source) => {
      expect(violations(FILE, source)).toHaveLength(1);
      expect(violations(EMPTY_STATE, source)).toEqual([]);
    });

    it('a hand-made toggle group of sibling buttons', () => {
      const source = '<div><button aria-pressed={a}>A</button><button aria-pressed={b}>B</button></div>';
      expect(violations(FILE, source)).toEqual([`${FILE}:1 hand-made toggle group (several aria-pressed controls); use Segmented`]);
    });

    it('a toggle group rendered by {#each}', () => {
      const source = '<div>{#each xs as x (x)}<button aria-pressed={x === v}>{x}</button>{/each}</div>';
      expect(violations(FILE, source)).toHaveLength(1);
      expect(violations(SEGMENTED, source)).toEqual([]);
    });

    it('a role="group" around a pressed toggle', () => {
      expect(violations(FILE, '<div role="group"><button aria-pressed={a}>A</button></div>')).toHaveLength(1);
    });

    it('a <table> without data-table', () => {
      expect(violations(FILE, '<table class="grid"><tbody></tbody></table>')).toEqual([
        `${FILE}:1 <table> without class data-table`,
      ]);
      expect(violations(FILE, '<table class="data-table cookies"><tbody></tbody></table>')).toEqual([]);
    });

    it('a button.link', () => {
      expect(violations(FILE, '<button class="link">x</button>')).toEqual([`${FILE}:1 button.link; use button.subtle`]);
      expect(violations(FILE, '<button class:link={on}>x</button>')).toHaveLength(1);
    });
  });

  describe('allows', () => {
    it('lone toggles, one per parent, even inside a repeated row', () => {
      const source =
        '<ul>{#each xs as x (x)}<li><span><button aria-pressed={x === r}>R</button><button>D</button></span></li>{/each}</ul>\n' +
        '<style>\n  span button[aria-pressed="true"] { color: var(--color-accent); }\n</style>';
      expect(violations(FILE, source)).toEqual([]);
    });

    it('.empty as a state modifier of another class', () => {
      const source = '<div class="row empty"></div>\n<style>\n  .row.empty input { color: var(--color-text-muted); }\n</style>';
      expect(violations(FILE, source)).toEqual([]);
    });
  });
});
