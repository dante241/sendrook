// Design tokens: one token file imported once before mount, the contract token
// set in light and dark, colours as values or aliases, every var() reference resolvable,
// and no hard-coded style anywhere in the component tree.

import { describe, expect, it } from 'vitest';
import {
  CONTRACT_TOKENS,
  SOURCES,
  definedTokens,
  formatViolation,
  parseCss,
  selectors,
  source,
  sourcesMatching,
  splitTop,
  tokenRules,
  undefinedReferences,
  varReferences,
  violations,
} from './design-css';

// AC-24 (M2): the guard discovers every folder under components/ itself; M2 adds console, docs, examples, palette;
// M3 (AC-09.j) adds config, env, prompt, template; M3B adds auth, cookies, secrets; M4R adds onboarding and
// workspaces (D39); M5A adds scripts and trust; M6B adds loadtest and monitors (D49-D60); M7A adds protocols;
// M9A adds apidesign; M11A adds extensions; M12A adds assistant.
const COMPONENT_DIRS = [
  'apidesign',
  'assistant',
  'auth',
  'body',
  'common',
  'config',
  'console',
  'cookies',
  'docs',
  'editor',
  'env',
  'examples',
  'export',
  'extensions',
  'git',
  'history',
  'import',
  'kv',
  'layout',
  'loadtest',
  'monitors',
  'onboarding',
  'palette',
  'prompt',
  'protocols',
  'request-settings',
  'runner',
  'scripts',
  'secrets',
  'sent',
  'settings',
  'shortcuts',
  'sidebar',
  'tabs',
  'template',
  'trust',
  'update',
  'viewer',
  'workspace',
  'workspaces',
];

/** Declarations of custom properties in rules scoped to `:root` (no media query). */
function rootTokens(): Set<string> {
  const names = new Set<string>();
  for (const r of tokenRules()) {
    if (r.at.length || !selectors(r).some((s) => s === ':root' || s === 'html')) continue;
    for (const d of r.decls) if (d.prop.startsWith('--')) names.add(d.prop);
  }
  return names;
}

/** Whether a declared value is a colour literal (not a size, font, shadow list, duration or layer). */
const isColourValue = (value: string) => /^(#[0-9a-f]+|rgba?\([^()]*\)|transparent|color-mix\(.*\))$/is.test(value.trim());

/** Root tokens whose value is a colour literal (not an alias of another token). */
function rootColourValues(): Set<string> {
  const names = new Set<string>();
  for (const r of tokenRules()) {
    if (r.at.length || !selectors(r).some((s) => s === ':root' || s === 'html')) continue;
    for (const d of r.decls) if (d.prop.startsWith('--') && isColourValue(d.value) && !d.value.includes('var(')) names.add(d.prop);
  }
  return names;
}

/** Custom properties of `[data-theme=dark]` rules outside any media query (always in effect in dark). */
function darkTokens(): Set<string> {
  const names = new Set<string>();
  for (const r of tokenRules()) {
    if (r.at.length || !selectors(r).some((s) => /\[data-theme=dark\]/.test(s))) continue;
    for (const d of r.decls) if (d.prop.startsWith('--')) names.add(d.prop);
  }
  return names;
}

function scannedSources(): [string, string][] {
  return [...sourcesMatching(/\.svelte$/), ...sourcesMatching(/^lib\/cm\/[^/]+\.ts$/)].filter(
    ([p]) => !p.endsWith('.test.ts'),
  );
}

function check(file: string, text: string): string[] {
  return violations(file, text).map(formatViolation);
}

function svelte(style: string): string {
  return `<script>let x = 1;</script>\n<div class="x">a</div>\n<style>\n${style}\n</style>\n`;
}

describe('design tokens', () => {
  it('main entry imports tokens.css then base.css exactly once each, before mounting', () => {
    const main = source('main.ts');
    const imports = [...main.matchAll(/^\s*import\s+['"]([^'"]+\.css)['"]/gm)].map((m) => m[1]);
    expect(imports.filter((p) => p === './lib/styles/tokens.css')).toHaveLength(1);
    expect(imports.filter((p) => p === './lib/styles/base.css')).toHaveLength(1);
    const tokens = main.indexOf('./lib/styles/tokens.css');
    const base = main.indexOf('./lib/styles/base.css');
    const mount = main.search(/\bmount\s*\(/);
    expect(mount).toBeGreaterThan(-1);
    expect(tokens).toBeLessThan(base);
    expect(base).toBeLessThan(mount);
  });

  it('defines every contract token on :root', () => {
    const root = rootTokens();
    expect(CONTRACT_TOKENS.filter((t) => !root.has(t))).toEqual([]);
  });

  it('redefines every root colour written as a value for the dark theme', () => {
    const dark = darkTokens();
    const colours = [...rootColourValues()];
    expect(colours.length).toBeGreaterThan(0);
    expect(colours.filter((t) => !dark.has(t))).toEqual([]);
  });

  it('writes every colour token as a hex, rgba(), transparent, a color-mix() of tokens or an alias', () => {
    const bad: string[] = [];
    const colour = /^(#[0-9a-f]{6}|rgba\([^()]*\)|transparent|var\(--[a-z0-9-]+\)|color-mix\(in srgb, var\(--[a-z0-9-]+\) \d+%, (transparent|black|white)\))$/i;
    for (const r of tokenRules()) {
      for (const d of r.decls) {
        if (isColourValue(d.value) && !colour.test(d.value)) bad.push(`${d.line} ${d.prop}: ${d.value}`);
      }
    }
    expect(bad).toEqual([]);
  });

  it('every var() in components, base.css and CodeMirror files names a defined token or a runtime variable', () => {
    const defined = definedTokens(tokenRules());
    const files = [
      ...sourcesMatching(/\.svelte$/),
      ['lib/styles/base.css', source('lib/styles/base.css')] as [string, string],
      ...sourcesMatching(/^lib\/cm\/[^/]+\.ts$/).filter(([p]) => !p.endsWith('.test.ts')),
    ];
    const refs = files.flatMap(([f, text]) => varReferences(f, text));
    expect(refs.length).toBeGreaterThan(0);
    expect(undefinedReferences(refs, defined)).toEqual([]);
  });

  it('reports an unknown token with file, line and name', () => {
    const defined = new Set(['--fg', '--m-get']);
    const src = svelte('.x {\n  color: var(--nope);\n  background: var(--fg);\n}');
    const refs = varReferences('lib/components/x/X.svelte', src);
    expect(undefinedReferences(refs, defined)).toEqual(['lib/components/x/X.svelte:5 --nope undefined']);
    const dynamic = varReferences('lib/components/x/X.svelte', '<i style:color={`var(--m-${m})`}></i>');
    expect(undefinedReferences(dynamic, defined)).toEqual([]);
  });
});

describe('hard-coded style', () => {
  it('finds no hard-coded style in any component or CodeMirror file', () => {
    const files = scannedSources();
    expect(files.length).toBeGreaterThan(0);
    expect(files.flatMap(([f, text]) => check(f, text))).toEqual([]);
  });

  it('reports a hex colour once with file, line, property and value', () => {
    const found = violations('lib/components/x/X.svelte', svelte('.x { color: #fff }'));
    expect(found).toHaveLength(1);
    expect(formatViolation(found[0])).toMatch(/^lib\/components\/x\/X\.svelte:4 color #fff/);
  });

  it.each([
    'padding: 12px',
    'transition: color 150ms',
    'font-family: Arial',
    'box-shadow: 0 1px 2px black',
    'cursor: pointer',
    'margin: 1rem',
    'gap: 0.5em',
    'inline-size: 10ch',
    'color: hsl(0 0% 50%)',
    'background: rgba(0,0,0,.5)',
    'color: red',
    'font-weight: 600',
    'line-height: 1.4',
    'border-radius: 4px',
    'color: oklch(0.5 0.1 200)',
    '--foo: 12px',
  ])('flags `%s` once', (decl) => {
    expect(violations('lib/components/x/X.svelte', svelte(`.x { ${decl} }`))).toHaveLength(1);
  });

  it('flags an inline style attribute literal', () => {
    const src = '<div style="color: #000">a</div>\n';
    expect(violations('lib/components/x/X.svelte', src)).toHaveLength(1);
  });

  it.each(['color: var(--fg)', 'border: 1px solid var(--sep)', 'margin: 0', 'color: currentColor'])(
    'accepts `%s`',
    (decl) => {
      expect(violations('lib/components/x/X.svelte', svelte(`.x { ${decl} }`))).toEqual([]);
    },
  );

  it('allows runtime geometry only in the listed file and property', () => {
    const indent = '<div style:padding-inline-start="calc(var(--indent) * {depth})" style:inline-size="{w}px">a</div>\n';
    expect(violations('lib/components/sidebar/Sidebar.svelte', indent).map((v) => v.prop)).toEqual(['inline-size']);
    expect(violations('lib/components/tabs/TabBar.svelte', indent).map((v) => v.prop)).toEqual(['inline-size']);
    const app = '<aside style:inline-size="{px}px"></aside>\n';
    expect(violations('App.svelte', app)).toEqual([]);
    expect(violations('lib/components/workspace/WorkspaceMenu.svelte', app)).toHaveLength(1);
  });

  it('the guard has exactly one source-tree block per component folder, CodeMirror and the app shell', () => {
    const guard = source('lib/styles/no-hardcoded-style.test.ts');
    const names = guardTreeNames(guard);
    // M4R adds the dev fixture pages as their own tree (the `lib/ui` kit block has a path name).
    const expected = [...COMPONENT_DIRS, 'dev', 'cm', 'app'];
    for (const name of expected) expect(names.filter((n) => n === name), `source tree ${name}`).toHaveLength(1);
    expect(names.filter((n) => !expected.includes(n))).toEqual([]);
    for (const dir of COMPONENT_DIRS) {
      expect(sourcesMatching(new RegExp(`^lib/components/${dir}/[^/]+\\.svelte$`)).length, dir).toBeGreaterThan(0);
    }
    expect(sourcesMatching(/^lib\/cm\/[^/]+\.ts$/).filter(([p]) => !p.endsWith('.test.ts')).length).toBeGreaterThan(0);
    expect(SOURCES['App.svelte']).toBeDefined();
  });
});

/** Folders under lib/components/ that hold a Svelte file, as the guard's `sourceTrees` finds them. */
function discoveredTrees(): string[] {
  const dirs = Object.keys(SOURCES).map((p) => /^lib\/components\/([^/]+)\/.*\.svelte$/.exec(p)?.[1]);
  return [...new Set(dirs.filter((d): d is string => !!d))].sort();
}

/** Strings of an array literal, expanding `...NAME` spreads of `const NAME = [...]` in `src`. */
function arrayStrings(src: string, literal: string): string[] {
  return splitTop(literal, ',').flatMap((part) => {
    const p = part.trim();
    const spread = p.match(/^\.\.\.(\w+)$/);
    if (spread) {
      const def = src.match(new RegExp(`const\\s+${spread[1]}\\b[^=]*=\\s*\\[([\\s\\S]*?)\\]`));
      if (def) return arrayStrings(src, def[1]);
      // AC-24: `const NAME = sourceTrees(...)` — the folders under components/ holding a Svelte file.
      return new RegExp(`const\\s+${spread[1]}\\s*=\\s*sourceTrees\\(`).test(src) ? discoveredTrees() : [];
    }
    const s = p.match(/^(['"`])([\w-]+)\1$/);
    return s ? [s[2]] : [];
  });
}

/** `describe("source tree <x>")` names: literal blocks plus blocks generated by `for (const t of [...])`. */
function guardTreeNames(src: string): string[] {
  const names = [...src.matchAll(/describe\(\s*(['"`])source tree ([\w-]+)\1/g)].map((m) => m[2]);
  for (const m of src.matchAll(/for\s*\(\s*const\s+(\w+)\s+of\s+\[([^\]]*)\]\s*\)\s*\{\s*describe\(\s*`source tree \$\{(\w+)\}`/g)) {
    if (m[1] === m[3]) names.push(...arrayStrings(src, m[2]));
  }
  return names;
}

// Keep the parser honest on the shapes the files above rely on.
describe('css reader', () => {
  it('reads selectors, media and declaration lines', () => {
    const rules = parseCss(':root {\n  --a: 1px;\n}\n@media (prefers-contrast: more) {\n  :root { --a: 2px; }\n}\n');
    expect(rules.map((r) => [r.selector, r.at, r.decls.map((d) => [d.prop, d.value, d.line])])).toEqual([
      [':root', [], [['--a', '1px', 2]]],
      [':root', ['@media (prefers-contrast: more)'], [['--a', '2px', 5]]],
    ]);
  });
});
