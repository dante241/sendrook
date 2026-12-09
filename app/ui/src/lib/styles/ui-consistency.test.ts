// UI consistency guard (AC-31, AC-04): every surface uses the shared primitives instead of re-creating them.
// - design classes (`.btn`, `.pop`, `.seg`, `.utabs`, `.box`, `.frow`, `.empty`, …): only `styles/components.css`
//   and the kit (`src/lib/ui/*.svelte`) style them; a screen asks its kit component for a variant instead;
// - empty / waiting / failed messages: only the kit styles `.note`, `.empty-state`;
// - mode switches: only `ui/Segmented.svelte` builds a toggle group. Elsewhere `aria-pressed` is for lone
//   toggles: no element, component, snippet or the template root may hold two or more `aria-pressed` controls
//   (or one repeated by `{#each}`), and no `role="group"` may hold one at any depth;
// - data tables: every `<table>` carries `data-table` (attribute or class);
// - text links: only `ui/Button.svelte` (`variant="link"`) puts the `.link` class on an element.

import { parse } from 'svelte/compiler';
import { describe, expect, it } from 'vitest';

const components = import.meta.glob('/src/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

const EMPTY_STATE = '/src/lib/ui/Empty.svelte';
const SEGMENTED = '/src/lib/ui/Segmented.svelte';
const isKit = (path: string) => /^\/src\/lib\/ui\/[^/]+\.svelte$/.test(path);

/** Classes of the design system, defined by `components.css` and the kit only. */
const DESIGN_CLASSES = new Set([
  'btn', 'pop', 'fld', 'input', 'search', 'seg', 'utabs', 'tabsbar', 'tabs', 'tab', 'tbl', 'box', 'frow', 'sheet',
  'alert', 'menu', 'mi', 'toast', 'empty', 'side-empty', 'meth', 'st', 'rstat', 'tag', 'kbd', 'tile', 'link',
]);

type Node = { type?: string; start?: number; end?: number; [key: string]: unknown };

const lineAt = (source: string, offset: number) => source.slice(0, offset).split('\n').length;

/** Value parts of an attribute (text and `{expression}` tags); `true` for a bare attribute. */
function attrParts(node: Node, name: string): Node[] | true | null {
  const attr = ((node.attributes as Node[] | undefined) ?? []).find((a) => a.type === 'Attribute' && a.name === name);
  if (!attr) return null;
  if (attr.value === true) return true;
  return (Array.isArray(attr.value) ? attr.value : [attr.value]) as Node[];
}

/** Static text of an attribute (`{expression}` parts dropped); `true` for a bare attribute. */
function attrText(node: Node, name: string): string | true | null {
  const parts = attrParts(node, name);
  if (parts === null || parts === true) return parts;
  return parts.map((p) => (p.type === 'Text' ? String(p.data) : ' ')).join('');
}

/**
 * Class names an expression can produce: string literals and template text, `{ name: cond }` object keys,
 * `[...]` items, both branches of `a ? b : c` and the operands of `&&` / `||` / `??` (never a condition or a
 * comparison operand).
 */
function exprClasses(e: Node | null | undefined): string[] {
  if (!e) return [];
  switch (e.type) {
    case 'Literal':
      return typeof e.value === 'string' ? e.value.split(/\s+/) : [];
    case 'TemplateLiteral':
      return (e.quasis as Node[]).flatMap((q) => String((q.value as { cooked?: string }).cooked ?? '').split(/\s+/));
    case 'ArrayExpression':
      return (e.elements as Node[]).flatMap(exprClasses);
    case 'ObjectExpression':
      return (e.properties as Node[]).flatMap((p) => {
        const key = p.key as Node | undefined;
        if (!key || p.computed) return [];
        return key.type === 'Identifier' ? [String(key.name)] : exprClasses(key);
      });
    case 'ConditionalExpression':
      return [...exprClasses(e.consequent as Node), ...exprClasses(e.alternate as Node)];
    case 'LogicalExpression':
      return [...exprClasses(e.left as Node), ...exprClasses(e.right as Node)];
    default:
      return [];
  }
}

function classes(node: Node): string[] {
  const parts = attrParts(node, 'class');
  const own = Array.isArray(parts)
    ? parts.flatMap((p) => (p.type === 'Text' ? String(p.data).split(/\s+/) : exprClasses(p.expression as Node)))
    : [];
  const directives = ((node.attributes as Node[] | undefined) ?? [])
    .filter((a) => a.type === 'ClassDirective')
    .map((a) => String(a.name));
  return [...own, ...directives].filter(Boolean);
}

const isElement = (node: Node) => node.type === 'RegularElement' || node.type === 'SvelteElement';
const COMPONENTS = new Set(['Component', 'SvelteComponent', 'SvelteSelf']);
/** Template children are not walked through these keys (they hold expressions, not markup). */
const SKIP = new Set(['expression', 'metadata', 'context', 'key', 'attributes', 'test', 'parameters']);

/** Template children of an owner: an element's or component's content, a snippet's body. */
const ownChildren = (node: Node) => (node.type === 'SnippetBlock' ? node.body : node.fragment);

/**
 * Elements and components reached from `nodes` without entering another one (or a snippet, rendered elsewhere),
 * each flagged when an `{#each}` lies on the way (so it renders many times).
 */
function directControls(nodes: unknown, repeated = false): { node: Node; repeated: boolean }[] {
  if (Array.isArray(nodes)) return nodes.flatMap((n) => directControls(n, repeated));
  if (!nodes || typeof nodes !== 'object') return [];
  const node = nodes as Node;
  if (isElement(node) || COMPONENTS.has(String(node.type))) return [{ node, repeated }];
  if (node.type === 'SnippetBlock') return [];
  const inner = repeated || node.type === 'EachBlock';
  return Object.entries(node)
    .filter(([key]) => !SKIP.has(key))
    .flatMap(([, child]) => directControls(child, inner));
}

/** Visits every template node (elements, components, blocks) below `value`. */
function walk(value: unknown, visit: (node: Node) => void): void {
  if (Array.isArray(value)) return value.forEach((v) => walk(v, visit));
  if (!value || typeof value !== 'object') return;
  const node = value as Node;
  if (node.type) visit(node);
  for (const [key, child] of Object.entries(node)) if (!SKIP.has(key)) walk(child, visit);
}

/** Wrappers whose argument still matches the element; `:not(...)` and other arguments match something else. */
const UNWRAP = new Set(['global', 'is', 'where', 'has']);

/** Every class compound of a selector (`.a.b > .c` → [['a','b'], ['c']]). */
function compounds(selector: string): string[][] {
  let text = selector.replace(/\[[^\]]*\]/g, '');
  // Innermost parentheses first: unwrap `:is(x)` & co. into their own compounds, drop any other argument.
  for (let prev = ''; prev !== text; ) {
    prev = text;
    text = text.replace(/:([\w-]+)\(([^()]*)\)/g, (_, name: string, inner: string) => (UNWRAP.has(name) ? ` ${inner} ` : ''));
  }
  return text
    .replace(/\([^)]*\)/g, '')
    .split(/[\s>+~,]+/)
    .map((c) => [...c.matchAll(/\.([\w-]+)/g)].map((m) => m[1]));
}

/** Splits a selector list on its top-level commas only (not those inside `:is(a, b)`). */
function splitList(text: string): string[] {
  const out = [''];
  let depth = 0;
  for (const ch of text) {
    if (ch === '(') depth++;
    else if (ch === ')') depth--;
    if (ch === ',' && depth === 0) out.push('');
    else out[out.length - 1] += ch;
  }
  return out;
}

function cssSelectors(source: string, sheet: Node | null): { selector: string; line: number }[] {
  const out: { selector: string; line: number }[] = [];
  const walkRules = (nodes: Node[]) => {
    for (const node of nodes) {
      if (node.type === 'Rule') {
        const prelude = node.prelude as Node;
        const text = source.slice(Number(prelude.start), Number(prelude.end));
        for (const selector of splitList(text)) out.push({ selector: selector.trim(), line: lineAt(source, Number(prelude.start)) });
        walkRules((node.block as Node).children as Node[]);
      } else if (node.type === 'Atrule' && node.block) walkRules((node.block as Node).children as Node[]);
    }
  };
  if (sheet) walkRules(sheet.children as Node[]);
  return out;
}

const isPressable = (n: Node) => attrText(n, 'aria-pressed') !== null;

/** Consistency violations of one component, as `path:line rule`. */
function violations(path: string, source: string): string[] {
  const ast = parse(source, { modern: true });
  const found: string[] = [];
  const at = (node: Node, rule: string) => found.push(`${path}:${lineAt(source, Number(node.start))} ${rule}`);

  if (!isKit(path)) {
    for (const { selector, line } of cssSelectors(source, ast.css as unknown as Node)) {
      const names = compounds(selector).flat();
      const design = names.find((n) => DESIGN_CLASSES.has(n));
      if (design) found.push(`${path}:${line} styles the design class .${design} (${selector}); use its lib/ui component`);
      else if (names.some((n) => n === 'note' || n === 'empty-state')) found.push(`${path}:${line} styles an empty state (${selector}); use Empty`);
    }
  }

  /** Toggle-group check of one owner of markup; `owner` is null for the template root. */
  const checkGroup = (owner: Node | null, children: unknown) => {
    if (path === SEGMENTED) return;
    const pressed = directControls(children).filter(({ node: n }) => isPressable(n));
    if (pressed.length >= 2 || pressed.some((p) => p.repeated)) {
      at(owner ?? pressed[0].node, 'hand-made toggle group (several aria-pressed controls); use Segmented');
      return;
    }
    if (!owner || attrText(owner, 'role') !== 'group') return;
    let inside = false;
    walk(children, (n) => {
      if (isPressable(n)) inside = true;
    });
    if (inside) at(owner, 'role="group" around an aria-pressed control; use Segmented');
  };

  checkGroup(null, ast.fragment);
  walk(ast.fragment, (node) => {
    if (isElement(node) && node.name === 'table' && attrText(node, 'data-table') === null && !classes(node).includes('data-table')) at(node, '<table> without class data-table');
    if (isElement(node) && !isKit(path) && classes(node).includes('link')) at(node, `<${String(node.name)}> with class link; use Button variant="link"`);
    if (isElement(node) || COMPONENTS.has(String(node.type)) || node.type === 'SnippetBlock') checkGroup(node, ownChildren(node));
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
      ['.note', '<p class="note">x</p>\n<style>\n  .note { color: var(--fg-2); }\n</style>'],
      ['.empty', '<p class="empty">x</p>\n<style>\n  .pane .empty { color: var(--fg-2); }\n</style>'],
      ['.empty-state', '<p class="empty-state">x</p>\n<style>\n  :global(.empty-state) { margin: 0; }\n</style>'],
    ])('a local %s rule', (_, source) => {
      expect(violations(FILE, source)).toHaveLength(1);
      expect(violations(EMPTY_STATE, source)).toEqual([]);
    });

    it.each([
      ['a local .btn', '.btn { color: var(--fg); }', '.btn'],
      ['a kit class reached through :global()', '.auth :global(.frow > .pop) { flex: 1; }', '.frow'],
      ['a chained state modifier', '.row.empty input { color: var(--fg-2); }', '.empty'],
      ['a pseudo-element of a kit class', '.host :global(.utabs)::-webkit-scrollbar { display: none; }', '.utabs'],
    ])('%s rule outside the kit', (_, rule, cls) => {
      const source = `<p>x</p>\n<style>\n  ${rule}\n</style>`;
      expect(violations(FILE, source)).toEqual([`${FILE}:3 styles the design class ${cls} (${rule.split(' {')[0]}); use its lib/ui component`]);
      expect(violations('/src/lib/ui/Demo.svelte', source)).toEqual([]);
    });

    it.each([
      [':is()', '.pane :is(.side, .note) { margin: 0; }'],
      [':where()', ':where(.empty-state) { margin: 0; }'],
      [':has()', '.pane:has(.note) { margin: 0; }'],
      ['nested :global(:is())', ':global(.pane :is(.empty)) { margin: 0; }'],
    ])('an empty-state rule wrapped in %s', (_, rule) => {
      expect(violations(FILE, `<p class="note">x</p>\n<style>\n  ${rule}\n</style>`)).toHaveLength(1);
    });

    it.each([
      ['the template root', '<button aria-pressed={a}>A</button><button aria-pressed={b}>B</button>'],
      ['an {#each} at the template root', '{#each xs as x (x)}<button aria-pressed={x === v}>{x}</button>{/each}'],
      ['an {#if} at the template root', '{#if on}<button aria-pressed={a}>A</button><button aria-pressed={b}>B</button>{/if}'],
      ['a component', '<Bar><button aria-pressed={a}>A</button><button aria-pressed={b}>B</button></Bar>'],
      ['a dynamic component', '<svelte:component this={Bar}><button aria-pressed={a}>A</button><button aria-pressed={b}>B</button></svelte:component>'],
      ['a snippet', '{#snippet modes()}{#each xs as x (x)}<button aria-pressed={x === v}>{x}</button>{/each}{/snippet}'],
    ])('a toggle group held by %s', (_, source) => {
      expect(violations(FILE, source)).toEqual([`${FILE}:1 hand-made toggle group (several aria-pressed controls); use Segmented`]);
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
      expect(violations(FILE, '<div role="group"><span>{#if on}<i><button aria-pressed={a}>A</button></i>{/if}</span></div>')).toEqual([
        `${FILE}:1 role="group" around an aria-pressed control; use Segmented`,
      ]);
    });

    it('a <table> without data-table', () => {
      expect(violations(FILE, '<table class="grid"><tbody></tbody></table>')).toEqual([
        `${FILE}:1 <table> without class data-table`,
      ]);
      expect(violations(FILE, '<table class="data-table cookies"><tbody></tbody></table>')).toEqual([]);
    });

    it('a .link outside the kit', () => {
      expect(violations(FILE, '<button class="link">x</button>')).toEqual([`${FILE}:1 <button> with class link; use Button variant="link"`]);
      expect(violations(FILE, '<a class="link" href="#x">x</a>')).toHaveLength(1);
      expect(violations(FILE, '<button class:link={on}>x</button>')).toHaveLength(1);
      expect(violations(FILE, '<button class={{ link: on }}>x</button>')).toHaveLength(1);
      expect(violations(FILE, "<button class={['tool', on && 'link']}>x</button>")).toHaveLength(1);
      expect(violations(FILE, "<button class=\"tool {on ? 'link' : 'subtle'}\">x</button>")).toHaveLength(1);
      expect(violations('/src/lib/ui/Button.svelte', '<button class="btn link">x</button>')).toEqual([]);
    });

    it('a <table> whose class expression lacks data-table', () => {
      expect(violations(FILE, "<table class={['grid']}><tbody></tbody></table>")).toHaveLength(1);
      expect(violations(FILE, "<table class={{ grid: on }}><tbody></tbody></table>")).toHaveLength(1);
    });
  });

  describe('allows', () => {
    it('lone toggles, one per parent, even inside a repeated row', () => {
      const source =
        '<ul>{#each xs as x (x)}<li><span><button aria-pressed={x === r}>R</button><button>D</button></span></li>{/each}</ul>\n' +
        '<style>\n  span button[aria-pressed="true"] { color: var(--accent); }\n</style>';
      expect(violations(FILE, source)).toEqual([]);
    });

    it('a class whose name only starts like a design class', () => {
      const source = '<div class="btn-row"></div>\n<style>\n  .btn-row .tabs-host { gap: var(--s1); }\n</style>';
      expect(violations(FILE, source)).toEqual([]);
    });

    it('data-table given by a class expression', () => {
      expect(violations(FILE, "<table class={['data-table']}><tbody></tbody></table>")).toEqual([]);
      expect(violations(FILE, "<table class={{ 'data-table': true, wide }}><tbody></tbody></table>")).toEqual([]);
      expect(violations(FILE, "<table class={wide ? 'data-table wide' : 'data-table'}><tbody></tbody></table>")).toEqual([]);
    });

    it('a class name compared in a condition, not applied', () => {
      expect(violations(FILE, "<button class={kind === 'link' ? 'subtle' : 'icon'}>x</button>")).toEqual([]);
    });

    it('a lone toggle beside another one in a snippet or a component (each its own parent)', () => {
      const source =
        '<button aria-pressed={a}>A</button>{#snippet s()}<button aria-pressed={b}>B</button>{/snippet}' +
        '<Bar><button aria-pressed={c}>C</button></Bar>';
      expect(violations(FILE, source)).toEqual([]);
    });

    it('empty-state classes excluded by :not() or an attribute value', () => {
      const source = '<p class="row">x</p>\n<style>\n  .row:not(.note, .empty) { margin: 0; }\n  .row[data-kind=".note"] { margin: 0; }\n</style>';
      expect(violations(FILE, source)).toEqual([]);
    });
  });
});
