// Icons come from the Lucide set through `ui/Icon.svelte` (AC-05.d): no screen, window or `lib/ui`
// control draws its own `<svg>`, except the two files that exist to draw one.

import { describe, expect, it } from 'vitest';

const screens = import.meta.glob(['/src/lib/components/**/*.svelte', '/src/lib/ui/**/*.svelte', '/src/*.svelte'], {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** The only files allowed to draw an svg: the app icon and the load test chart. */
const allowed = ['/src/lib/ui/AppIcon.svelte', '/src/lib/ui/LineChart.svelte'];

/** `path:line` of every `<svg` in a source. */
function inlineSvgs(path: string, source: string): string[] {
  return [...source.matchAll(/<svg\b/g)].map((m) => `${path}:${source.slice(0, m.index).split('\n').length}`);
}

/** Every inline svg outside the allowed files. */
function offenders(sources: Record<string, string>): string[] {
  return Object.entries(sources)
    .filter(([p]) => !allowed.includes(p))
    .flatMap(([p, s]) => inlineSvgs(p, s));
}

describe('no inline svg', () => {
  it('ac13_e_scans the screens, the lib/ui controls and the window entries', () => {
    expect(Object.keys(screens).length).toBeGreaterThan(20);
    // Every root `.svelte` is a window entry, so `LoadTestWindow.svelte` is scanned as soon as it exists.
    for (const entry of ['/src/App.svelte', '/src/SettingsWindow.svelte', '/src/WorkspacesWindow.svelte', '/src/RunnerWindow.svelte', '/src/lib/ui/Button.svelte'])
      expect(screens[entry], entry).toBeDefined();
  });

  it('ac13_e_exactly AppIcon and LineChart may draw an svg, and both do', () => {
    expect(allowed).toEqual(['/src/lib/ui/AppIcon.svelte', '/src/lib/ui/LineChart.svelte']);
    for (const p of allowed) expect(inlineSvgs(p, screens[p] ?? ''), p).not.toEqual([]);
  });

  it('ac13_e_no other scanned file draws its own svg; icons go through Icon', () => {
    expect(offenders(screens)).toEqual([]);
  });

  it('ac13_e_a new lib/ui file or the load test window with an svg is flagged', () => {
    const svg = '<span>\n  <svg viewBox="0 0 1 1"></svg>\n</span>';
    expect(offenders({ '/src/lib/ui/Sparkline.svelte': svg })).toEqual(['/src/lib/ui/Sparkline.svelte:2']);
    expect(offenders({ '/src/LoadTestWindow.svelte': svg })).toEqual(['/src/LoadTestWindow.svelte:2']);
    expect(offenders({ '/src/lib/ui/LineChart.svelte': svg })).toEqual([]);
  });

  it('flags a hand-written svg with its line', () => {
    expect(inlineSvgs('/src/lib/components/x/X.svelte', '<span>\n  <svg viewBox="0 0 1 1"></svg>\n</span>')).toEqual(['/src/lib/components/x/X.svelte:2']);
    expect(inlineSvgs('/src/lib/components/x/X.svelte', '<Icon name="pin" size={14} />')).toEqual([]);
  });
});
