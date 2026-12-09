// Modules replaced by the kit (`src/lib/ui`) and the notification store are gone (AC-29.c): nothing
// imports them any more.

import { describe, expect, it } from 'vitest';

const sources = import.meta.glob(['/src/**/*.{ts,svelte}', '/tests/**/*.{ts,svelte}'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const GONE = [
  'common/Modal',
  'common/EmptyState',
  'common/Toasts',
  'common/CountBadge',
  'common/VirtualList',
  'common/Segmented',
  'stores/toasts',
  'env/EnvSwitchDialog',
];

/** `path:line specifier` of every import of a removed module. */
function legacyImports(path: string, source: string): string[] {
  const out: string[] = [];
  for (const m of source.matchAll(/(?:from|import)\s*\(?\s*['"]([^'"]+)['"]/g)) {
    const spec = m[1].replace(/\.(svelte|ts)$/, '');
    if (GONE.some((g) => spec === g || spec.endsWith(`/${g}`))) out.push(`${path}:${source.slice(0, m.index).split('\n').length} ${m[1]}`);
  }
  return out;
}

describe('legacy imports', () => {
  it('scans the app and its tests', () => {
    expect(Object.keys(sources).length).toBeGreaterThan(50);
  });

  it('no source imports a removed module', () => {
    // The acceptance tests of the removal name the modules as paths, never import them.
    expect(Object.entries(sources).flatMap(([p, s]) => legacyImports(p, s))).toEqual([]);
  });

  it('flags static and dynamic imports, with or without the extension', () => {
    const file = '/src/lib/x.ts';
    // Built from parts so this file holds no import of a removed module for the scans to find.
    const from = (spec: string) => `import X from '${spec}';`;
    const dynamic = (spec: string) => `const m = await import('${spec}');`;
    const modal = ['./components', 'common', 'Modal.svelte'].join('/');
    expect(legacyImports(file, from(modal))).toEqual([`${file}:1 ${modal}`]);
    expect(legacyImports(file, dynamic(['..', 'stores', 'toasts'].join('/')))).toHaveLength(1);
    expect(legacyImports(file, `${from('../ui/Sheet.svelte')}\n${from('../stores/notify')}`)).toEqual([]);
    expect(legacyImports(file, from('./common/ModalHelper'))).toEqual([]);
  });
});
