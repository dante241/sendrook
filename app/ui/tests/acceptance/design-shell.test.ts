// Window shell: a draggable title strip on macOS only (controls never inside
// it), see-through window background with a translucent sidebar on macOS, and
// solid surfaces everywhere else.

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { Palette, parseCss, selectors, source, sourcesMatching, tokenRules, type Ctx } from './design-css';
import { ID, appInfo, bootWorkspace, byTestId, one, openRequest } from './harness';

const DRAG = '[data-tauri-drag-region]';

/** `background*` declarations of every `<style>` block in `files`, plus base.css. */
function backgrounds(files: [string, string][]): { file: string; selector: string; value: string }[] {
  const out: { file: string; selector: string; value: string }[] = [];
  const add = (file: string, css: string) => {
    for (const r of parseCss(css)) {
      for (const d of r.decls) if (d.prop === 'background' || d.prop === 'background-color') out.push({ file, selector: r.selector, value: d.value });
    }
  };
  for (const [file, text] of files) for (const m of text.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) add(file, m[1]);
  return out;
}

function styleOf(path: string): string {
  return [...source(path).matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].map((m) => m[1]).join('\n');
}

describe('window shell', () => {
  it('macOS has a title strip that drags the window', async () => {
    await bootWorkspace({ info: appInfo({ platform: 'macos', appearance: null }) });
    const bar = await waitFor(() => {
      const el = one('titlebar');
      if (!el) throw new Error('titlebar missing');
      return el;
    });
    expect(bar.hasAttribute('data-tauri-drag-region')).toBe(true);
  });

  it('no button, input, tab or filter sits inside a drag region', async () => {
    await bootWorkspace({ info: appInfo({ platform: 'macos', appearance: null }) });
    await openRequest(ID.list, true);
    await waitFor(() => expect(one('titlebar')).not.toBeNull());
    const interactive = [
      ...document.querySelectorAll<HTMLElement>('button, input, select, textarea, [role="tab"]'),
      ...byTestId('tab'),
      ...byTestId('sidebar-filter'),
    ];
    expect(byTestId('tab').length).toBeGreaterThan(0);
    expect(byTestId('sidebar-filter').length).toBeGreaterThan(0);
    const inside = interactive.filter((el) => el.closest(DRAG)).map((el) => el.dataset.testid ?? el.tagName);
    expect(inside).toEqual([]);
  });

  it.each(['windows', 'linux'])('%s keeps the system title bar', async (platform) => {
    await bootWorkspace({ info: appInfo({ platform, appearance: null }) });
    await waitFor(() => expect(document.documentElement.classList.contains(`platform-${platform}`)).toBe(true));
    expect(one('titlebar')).toBeNull();
    expect(document.querySelector(DRAG)).toBeNull();
  });

  it('the title strip is sized by the titlebar and traffic-light tokens', () => {
    const css = styleOf('App.svelte');
    expect(css).toContain('var(--titlebar-height)');
    expect(css).toContain('var(--traffic-light-inset)');
  });
});

describe('window materials', () => {
  const alpha = (ctx: Ctx, name: string) => new Palette(tokenRules(), ctx).color(name).a;

  it.each(['light', 'dark'] as const)('macOS %s: sidebar is translucent and the app background transparent', (theme) => {
    const ctx: Ctx = { theme, platform: 'macos' };
    expect(alpha(ctx, '--color-sidebar')).toBeLessThan(1);
    expect(alpha(ctx, '--color-app-bg')).toBe(0);
  });

  it.each(['light', 'dark'] as const)('off macOS %s: sidebar and app background are solid', (theme) => {
    for (const platform of ['windows', 'linux'] as const) {
      expect(alpha({ theme, platform }, '--color-sidebar')).toBe(1);
      expect(alpha({ theme, platform }, '--color-app-bg')).toBe(1);
    }
  });

  it('surfaces are solid in every theme, platform and contrast setting', () => {
    for (const theme of ['light', 'dark'] as const)
      for (const platform of ['macos', 'windows', 'linux'] as const)
        for (const contrastMore of [false, true]) expect(alpha({ theme, platform, contrastMore }, '--color-surface')).toBe(1);
  });

  it('page, body and app root paint the app background; sidebar and panes use their tokens', () => {
    const base = parseCss(source('lib/styles/base.css'));
    const app = parseCss(styleOf('App.svelte'));
    const painted = (sel: string) =>
      [...base, ...app].some(
        (r) =>
          selectors(r).some((s) => s.replace(/:global\((.*)\)/, '$1') === sel) &&
          r.decls.some((d) => /^background(-color)?$/.test(d.prop) && d.value === 'var(--color-app-bg)'),
      );
    expect(painted('html'), 'html').toBe(true);
    expect(painted('body'), 'body').toBe(true);
    expect(backgrounds([['App.svelte', source('App.svelte')]]).some((b) => b.value === 'var(--color-app-bg)')).toBe(true);

    const shell: [string, string] = ['App.svelte', source('App.svelte')];
    const uses = (dir: string, token: string) =>
      backgrounds([shell, ...sourcesMatching(new RegExp(`^lib/components/${dir}/[^/]+\\.svelte$`))]).some((b) =>
        b.value.includes(`var(${token})`),
      );
    expect(uses('sidebar', '--color-sidebar'), 'sidebar').toBe(true);
    for (const dir of ['editor', 'viewer', 'tabs']) expect(uses(dir, '--color-surface'), dir).toBe(true);
  });
});
