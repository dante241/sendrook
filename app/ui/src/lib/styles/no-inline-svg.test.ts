// Icons come from the Lucide set through `ui/Icon.svelte` (AC-05.d): no screen or window draws its own
// `<svg>`.

import { describe, expect, it } from 'vitest';

const screens = import.meta.glob(
  ['/src/lib/components/**/*.svelte', '/src/App.svelte', '/src/SettingsWindow.svelte', '/src/WorkspacesWindow.svelte'],
  { query: '?raw', import: 'default', eager: true },
) as Record<string, string>;

/** `path:line` of every `<svg` in a source. */
function inlineSvgs(path: string, source: string): string[] {
  return [...source.matchAll(/<svg\b/g)].map((m) => `${path}:${source.slice(0, m.index).split('\n').length}`);
}

describe('no inline svg', () => {
  it('scans the screens and the window entries', () => {
    expect(Object.keys(screens).length).toBeGreaterThan(20);
    for (const entry of ['/src/App.svelte', '/src/SettingsWindow.svelte', '/src/WorkspacesWindow.svelte']) expect(screens[entry], entry).toBeDefined();
  });

  it('no screen draws its own svg; icons go through Icon', () => {
    expect(Object.entries(screens).flatMap(([p, s]) => inlineSvgs(p, s))).toEqual([]);
  });

  it('flags a hand-written svg with its line', () => {
    expect(inlineSvgs('/src/lib/components/x/X.svelte', '<span>\n  <svg viewBox="0 0 1 1"></svg>\n</span>')).toEqual(['/src/lib/components/x/X.svelte:2']);
    expect(inlineSvgs('/src/lib/components/x/X.svelte', '<Icon name="pin" size={14} />')).toEqual([]);
  });
});
