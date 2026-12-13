// Window shell: no title strip; the toolbar (one row with the request tabs) and the sidebar head drag the
// window (no control is a drag region itself), see-through window background with a translucent sidebar on macOS, and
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
  it('macOS drags the window from the toolbar and the sidebar head, with no title strip', async () => {
    await bootWorkspace({ info: appInfo({ platform: 'macos', appearance: null }) });
    const bar = await waitFor(() => {
      const el = one('toolbar');
      if (!el) throw new Error('toolbar missing');
      return el;
    });
    expect(bar.hasAttribute('data-tauri-drag-region')).toBe(true);
    expect(one('sidebar-toggle')!.closest('.side-top')!.hasAttribute('data-tauri-drag-region')).toBe(true);
    expect(one('titlebar')).toBeNull();
  });

  it('no button, input, tab or filter is a drag region itself', async () => {
    await bootWorkspace({ info: appInfo({ platform: 'macos', appearance: null }) });
    await openRequest(ID.list, true);
    await waitFor(() => expect(one('toolbar')).not.toBeNull());
    const interactive = [
      ...document.querySelectorAll<HTMLElement>('button, input, select, textarea, [role="tab"]'),
      ...byTestId('tab'),
      ...byTestId('sidebar-filter'),
    ];
    expect(byTestId('tab').length).toBeGreaterThan(0);
    expect(byTestId('sidebar-filter').length).toBeGreaterThan(0);
    // A drag region drags only from itself, so toolbar buttons inside it keep their clicks.
    const dragging = interactive.filter((el) => el.matches(DRAG)).map((el) => el.dataset.testid ?? el.tagName);
    expect(dragging).toEqual([]);
  });

  it.each(['windows', 'linux'])('%s has no title strip either', async (platform) => {
    await bootWorkspace({ info: appInfo({ platform, appearance: null }) });
    await waitFor(() => expect(document.documentElement.classList.contains(`platform-${platform}`)).toBe(true));
    expect(one('titlebar')).toBeNull();
    expect(one('toolbar')).not.toBeNull();
  });

  it('the sidebar is flush with the window: no margin, rounded corners or shadow, one hairline on its right', () => {
    const rules = [...parseCss(source('lib/styles/components.css')), ...parseCss(styleOf('App.svelte'))].filter(
      (r) => selectors(r).some((s) => /(^|\s)\.side$/.test(s)),
    );
    expect(rules.length).toBeGreaterThan(0);
    for (const r of rules) {
      for (const d of r.decls) expect(d.prop, `${r.selector} ${d.prop}`).not.toMatch(/^(margin|border-radius|box-shadow)/);
    }
    const right = rules.flatMap((r) => r.decls).filter((d) => d.prop === 'border-right');
    expect(right.map((d) => d.value)).toEqual(['var(--hairline) solid var(--sep)']);
  });

  it('the sidebar head is sized by the titlebar token and the toolbar leaves the traffic-light inset', () => {
    const head = parseCss(source('lib/styles/components.css')).filter((r) => selectors(r).includes('.side-top'));
    expect(head.some((r) => r.decls.some((d) => d.prop === 'height' && d.value === 'var(--h-titlebar)'))).toBe(true);
    expect(source('lib/components/layout/WindowToolbar.svelte')).toContain('var(--w-traffic)');
  });

  it('the main toolbar row with the tabs is as tall as the title bar and has no tab strip under it', () => {
    const kit = parseCss(source('lib/styles/components.css'));
    const row = kit.filter((r) => selectors(r).includes('.tbar.unified'));
    expect(row.some((r) => r.decls.some((d) => d.prop === 'height' && d.value === 'var(--h-titlebar)'))).toBe(true);
    const tabs = kit.filter((r) => selectors(r).includes('.tbar.unified .tabs'));
    expect(tabs.some((r) => r.decls.some((d) => d.prop === 'border-bottom' && d.value === '0'))).toBe(true);
    expect(source('lib/components/layout/WindowToolbar.svelte')).toContain('class="tbar unified"');
  });
});

describe('window materials', () => {
  const alpha = (ctx: Ctx, name: string) => new Palette(tokenRules(), ctx).color(name).a;

  it.each(['light', 'dark'] as const)('macOS %s: sidebar is translucent and the app background transparent', (theme) => {
    const ctx: Ctx = { theme, platform: 'macos' };
    expect(alpha(ctx, '--bg-sidebar')).toBeLessThan(1);
    expect(alpha(ctx, '--bg-app')).toBe(0);
  });

  it.each(['light', 'dark'] as const)('off macOS %s: sidebar and app background are solid', (theme) => {
    for (const platform of ['windows', 'linux'] as const) {
      expect(alpha({ theme, platform }, '--bg-sidebar')).toBe(1);
      expect(alpha({ theme, platform }, '--bg-app')).toBe(1);
    }
  });

  it('surfaces are solid in every theme, platform and contrast setting', () => {
    for (const theme of ['light', 'dark'] as const)
      for (const platform of ['macos', 'windows', 'linux'] as const)
        for (const contrastMore of [false, true]) expect(alpha({ theme, platform, contrastMore }, '--bg-2')).toBe(1);
  });

  it('page, body and app root paint the app background; sidebar and panes use their tokens', () => {
    const base = parseCss(source('lib/styles/base.css'));
    const app = parseCss(styleOf('App.svelte'));
    const painted = (sel: string) =>
      [...base, ...app].some(
        (r) =>
          selectors(r).some((s) => s.replace(/:global\((.*)\)/, '$1') === sel) &&
          r.decls.some((d) => /^background(-color)?$/.test(d.prop) && d.value === 'var(--bg-app)'),
      );
    expect(painted('html'), 'html').toBe(true);
    expect(painted('body'), 'body').toBe(true);
    expect(backgrounds([['App.svelte', source('App.svelte')]]).some((b) => b.value === 'var(--bg-app)')).toBe(true);

    const shell: [string, string] = ['App.svelte', source('App.svelte')];
    const uses = (dir: string, token: string) =>
      backgrounds([shell, ...sourcesMatching(new RegExp(`^lib/components/${dir}/[^/]+\\.svelte$`))]).some((b) =>
        b.value.includes(`var(${token})`),
      );
    const kit = parseCss(source('lib/styles/components.css'));
    const side = kit.some((r) => selectors(r).includes('.side') && r.decls.some((d) => /^background/.test(d.prop) && d.value === 'var(--bg-sidebar)'));
    expect(side || uses('sidebar', '--bg-sidebar'), 'sidebar').toBe(true);
    // M4R (D17): the content panes paint the window colour `--bg` beside the sidebar.
    for (const dir of ['editor', 'viewer', 'tabs']) expect(uses(dir, '--bg'), dir).toBe(true);
  });
});
