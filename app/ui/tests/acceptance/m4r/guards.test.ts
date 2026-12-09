// Source-level rules of the redesign, checked independently of the app's own guards: design
// classes owned by `lib/ui` + `components.css` (AC-04), Lucide icons only (AC-05.a/d), locale
// parity and copy rules, no hard-coded style, flexible widths (AC-27), and removed modules (AC-29.c).
//
// | Clause  | Tests |
// | AC-04.a | ac04_a_no_design_class_styled_outside_the_kit, ac04_a_detector_flags_a_local_btn, ac04_a_no_app_wide_button_rule |
// | AC-04.b | ac04_b_kit_and_components_css_define_design_classes, ac04_b_workspace_tile_colours_are_kit_classes |
// | AC-04.c | ac04_c_no_half_pixel_border_literal, ac04_c_detector_hairline_rules |
// | AC-04.d | ac04_d_focus_visible_without_outline_draws_the_ring |
// | AC-04.e | ac04_e_components_css_has_no_hard_coded_style |
// | AC-04.f | ac04_f_no_hand_made_pressed_groups_and_tables_are_marked |
// | AC-05.a | ac05_a_lucide_pinned_exactly_and_locked |
// | AC-05.d | ac05_d_no_inline_svg_in_screens |
// | AC-27.a | ac27_a_every_ftl_has_the_same_keys_in_en_and_vi |
// | AC-27.b | ac27_b_no_em_dash_in_any_ftl |
// | AC-27.c | ac27_c_no_hard_coded_style_in_kit_components_and_windows |
// | AC-27.d | ac27_d_no_fixed_widths_and_labels_ellipsize, ac27_d_cut_tab_label_has_a_title |
// | AC-29.c | ac29_c_removed_modules_have_no_importers |

import { describe, expect, it } from 'vitest';
import { hardcoded, parseCss, selectors, violations, type Rule } from '../design-css';
import { localeSources, openRequest, tabs } from '../harness';
import { ID, bootShop, componentsSheet, lineOf, mustRead, repoFile, uiSources } from './helpers';
import { tileColor } from '../../../src/lib/components/workspace/switching';

const DESIGN_CLASSES = [
  'btn', 'pop', 'fld', 'input', 'search', 'seg', 'utabs', 'tabsbar', 'tabs', 'tab', 'tbl', 'box', 'frow', 'sheet',
  'alert', 'menu', 'mi', 'toast', 'empty', 'side-empty', 'meth', 'st', 'rstat', 'tag', 'kbd', 'tile', 'link',
];
const CLASS_RE = new RegExp(`\\.(${DESIGN_CLASSES.join('|')})(?![\\w-])`);

/** `[file, line, selector]` of local `<style>` rules that style a design class. */
function localDesignRules(file: string, src: string): string[] {
  const out: string[] = [];
  for (const m of src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
    const start = (m.index ?? 0) + m[0].indexOf('>') + 1;
    for (const rule of parseCss(m[1], lineOf(src, start))) {
      if (rule.at.some((a) => a.startsWith('@keyframes'))) continue;
      const hit = selectors(rule).find((s) => CLASS_RE.test(s));
      if (hit) out.push(`${file}:${rule.line} ${hit}`);
    }
  }
  return out;
}

const svelteFiles = () => uiSources('src', /\.svelte$/);
const isKit = (p: string) => /^src\/lib\/ui\/[^/]+\.svelte$/.test(p);

describe('design class ownership', () => {
  it('ac04_a_no_design_class_styled_outside_the_kit', () => {
    const bad = svelteFiles()
      .filter(([p]) => !isKit(p) && !p.startsWith('src/dev/'))
      .flatMap(([p, s]) => localDesignRules(p, s));
    expect(bad).toEqual([]);
  });

  it('ac04_a_detector_flags_a_local_btn', () => {
    const src = '<button class="btn">x</button>\n<style>\n  .btn { color: var(--fg); }\n</style>';
    expect(localDesignRules('lib/components/x/X.svelte', src)).toEqual(['lib/components/x/X.svelte:3 .btn']);
    expect(localDesignRules('lib/components/x/X.svelte', '<style>\n  .btn-row { gap: 0; }\n</style>')).toEqual([]);
  });

  it('ac04_b_kit_and_components_css_define_design_classes', () => {
    const css = componentsSheet().flatMap((r) => selectors(r));
    for (const c of ['btn', 'pop', 'seg', 'utabs', 'tbl', 'sheet', 'alert', 'menu', 'empty', 'meth', 'st', 'kbd']) {
      expect(css.some((s) => new RegExp(`\\.${c}(?![\\w-])`).test(s)), `.${c} in components.css`).toBe(true);
    }
    expect(svelteFiles().some(([p]) => isKit(p)), 'src/lib/ui/*.svelte').toBe(true);
  });

  it('ac04_a_no_app_wide_button_rule', () => {
    // A bezel on every `button` would frame list rows, plain and link buttons: buttons look like their kit class.
    const bare = /:global\(\s*button\s*(?:[:),]|$)/;
    const bad = svelteFiles().flatMap(([p, s]) => styleRules(s).filter((r) => bare.test(r.selector)).map((r) => `${p}:${r.line} ${r.selector}`));
    expect(bad).toEqual([]);
  });

  it('ac04_b_workspace_tile_colours_are_kit_classes', () => {
    // The switcher and the workspaces window draw the same initials tile, so its colours live in the kit.
    const css = componentsSheet().flatMap((r) => selectors(r));
    const colours = new Set(Array.from({ length: 200 }, (_, i) => tileColor(`/Users/demo/ws-${i}`)));
    for (const c of colours) expect(css, `.ws-ico.tint-${c} in components.css`).toContain(`.ws-ico.tint-${c}`);
  });
});

const HALF = /(^|[^\d.])0?\.5px\b/;

function halfPixelBorders(file: string, rules: Rule[]): string[] {
  return rules.flatMap((r) => r.decls.filter((d) => /^border/.test(d.prop) && HALF.test(d.value)).map((d) => `${file}:${d.line} ${d.prop}: ${d.value}`));
}

function styleRules(src: string): Rule[] {
  return [...src.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)].flatMap((m) => parseCss(m[1], lineOf(src, m.index ?? 0)));
}

describe('hairlines and focus', () => {
  it('ac04_c_no_half_pixel_border_literal', () => {
    const bad = [
      ...halfPixelBorders('lib/styles/components.css', componentsSheet()),
      ...halfPixelBorders('lib/styles/base.css', parseCss(mustRead('app/ui/src/lib/styles/base.css'))),
      ...svelteFiles().flatMap(([p, s]) => halfPixelBorders(p, styleRules(s))),
    ];
    expect(bad).toEqual([]);
  });

  it('ac04_c_detector_hairline_rules', () => {
    const rules = parseCss('.a { border-bottom: .5px solid var(--sep); }\n.b { border: var(--hairline) solid var(--sep); }\n.c { border: 1px solid var(--sep); }');
    expect(halfPixelBorders('x.css', rules)).toEqual(['x.css:1 border-bottom: .5px solid var(--sep)']);
  });

  it('ac04_d_focus_visible_without_outline_draws_the_ring', () => {
    const sheets: [string, Rule[]][] = [
      ['lib/styles/components.css', componentsSheet()],
      ['lib/styles/base.css', parseCss(mustRead('app/ui/src/lib/styles/base.css'))],
      ...svelteFiles().map(([p, s]) => [p, styleRules(s)] as [string, Rule[]]),
    ];
    const bad: string[] = [];
    for (const [file, rules] of sheets) {
      for (const r of rules) {
        if (!r.selector.includes(':focus-visible')) continue;
        const outlineNone = r.decls.some((d) => d.prop === 'outline' && /^(none|0)$/.test(d.value.trim()));
        const ring = r.decls.some((d) => d.prop === 'box-shadow' && /0 0 0 3px var\(--focus\)/.test(d.value));
        if (outlineNone && !ring) bad.push(`${file}:${r.line} ${r.selector}`);
      }
    }
    expect(bad).toEqual([]);
    expect(
      componentsSheet().some((r) => r.selector.includes(':focus-visible') && r.decls.some((d) => /0 0 0 3px var\(--focus\)/.test(d.value))),
      'components.css draws the 3px focus ring',
    ).toBe(true);
  });

  it('ac04_e_components_css_has_no_hard_coded_style', () => {
    const bad: string[] = [];
    for (const r of componentsSheet()) {
      if (r.at.some((a) => a.startsWith('@keyframes'))) continue;
      for (const d of r.decls) {
        if (d.prop.startsWith('--')) continue;
        if (d.prop === 'box-shadow' && /^0 0 0 3px var\(--focus\)$/.test(d.value.trim())) continue;
        const why = hardcoded(d.prop, d.value, false);
        if (why) bad.push(`components.css:${d.line} ${d.prop}: ${d.value} (${why})`);
      }
    }
    expect(bad).toEqual([]);
  });
});

describe('kit-only controls', () => {
  it('ac04_f_no_hand_made_pressed_groups_and_tables_are_marked', () => {
    const groups: string[] = [];
    const tables: string[] = [];
    for (const [p, src] of svelteFiles()) {
      if (p.startsWith('src/dev/')) continue;
      const markup = src.replace(/<script[\s\S]*?<\/script>|<style[\s\S]*?<\/style>/g, (m) => m.replace(/[^\n]/g, ' '));
      if (p !== 'src/lib/ui/Segmented.svelte') {
        const pressed = [...markup.matchAll(/<button\b[^>]*aria-pressed/g)].map((m) => m.index ?? 0);
        const inEach = pressed.some((i) => {
          const before = markup.slice(0, i);
          return before.lastIndexOf('{#each') > before.lastIndexOf('{/each}');
        });
        const near = pressed.some((i, k) => k > 0 && lineOf(markup, i) - lineOf(markup, pressed[k - 1]) <= 12);
        if (inEach || near) groups.push(`${p}:${lineOf(markup, pressed[0])}`);
      }
      for (const m of markup.matchAll(/<table\b[^>]*>/g)) {
        if (!/data-table/.test(m[0])) tables.push(`${p}:${lineOf(markup, m.index ?? 0)}`);
      }
    }
    expect(groups, 'aria-pressed groups outside lib/ui/Segmented.svelte').toEqual([]);
    expect(tables, '<table> without data-table').toEqual([]);
  });
});

describe('icons', () => {
  it('ac05_a_lucide_pinned_exactly_and_locked', () => {
    const pkg = JSON.parse(mustRead('app/ui/package.json'));
    const version = pkg.dependencies?.['@lucide/svelte'] ?? pkg.devDependencies?.['@lucide/svelte'];
    expect(version, '@lucide/svelte in package.json').toBeDefined();
    expect(version).toMatch(/^\d+\.\d+\.\d+$/);
    const lock = repoFile('pnpm-lock.yaml') ?? repoFile('app/ui/pnpm-lock.yaml') ?? '';
    expect(lock).toMatch(/['"]?@lucide\/svelte['"]?@?/);
  });

  it('ac05_d_no_inline_svg_in_screens', () => {
    const scope = svelteFiles().filter(
      ([p]) => p.startsWith('src/lib/components/') || ['src/App.svelte', 'src/SettingsWindow.svelte', 'src/WorkspacesWindow.svelte'].includes(p),
    );
    expect(scope.length).toBeGreaterThan(20);
    const bad = scope.flatMap(([p, s]) => [...s.matchAll(/<svg\b/g)].map((m) => `${p}:${lineOf(s, m.index ?? 0)}`));
    expect(bad).toEqual([]);
  });
});

function ftlIds(text: string): string[] {
  return text
    .split('\n')
    .filter((l) => /^[a-zA-Z][\w-]*\s*=/.test(l))
    .map((l) => l.split('=')[0].trim())
    .sort();
}

describe('copy', () => {
  it('ac27_a_every_ftl_has_the_same_keys_in_en_and_vi', () => {
    const src = localeSources();
    const files = Object.keys(src).filter((p) => p.includes('/locales/en/'));
    expect(files.length).toBeGreaterThan(5);
    for (const en of files) {
      const vi = en.replace('/locales/en/', '/locales/vi/');
      expect(src[vi], `${vi} exists`).toBeDefined();
      expect(ftlIds(src[vi]), vi).toEqual(ftlIds(src[en]));
    }
    expect(Object.keys(src).filter((p) => p.includes('/locales/vi/')).length).toBe(files.length);
  });

  it('ac27_b_no_em_dash_in_any_ftl', () => {
    const bad = Object.entries(localeSources()).flatMap(([p, t]) =>
      t.split('\n').flatMap((l, i) => (l.includes('\u2014') ? [`${p.replace(/^.*locales\//, 'locales/')}:${i + 1}`] : [])),
    );
    expect(bad).toEqual([]);
  });

  it('ac27_c_no_hard_coded_style_in_kit_components_and_windows', () => {
    const scope = svelteFiles().filter(
      ([p]) =>
        p.startsWith('src/lib/ui/') ||
        p.startsWith('src/lib/components/') ||
        ['src/App.svelte', 'src/SettingsWindow.svelte', 'src/WorkspacesWindow.svelte'].includes(p),
    );
    const bad = scope
      .flatMap(([p, s]) => violations(p.replace(/^src\//, ''), s))
      .filter((v) => !/[{}]/.test(v.value))
      .map((v) => `${v.file}:${v.line} ${v.prop} ${v.value} (${v.reason})`);
    expect(bad).toEqual([]);
    const guard = uiSources('src', /no-hardcoded[\w-]*\.test\.ts$/);
    expect(guard.length, 'no-hardcoded guard').toBeGreaterThan(0);
    const text = guard.map(([, t]) => t).join('\n');
    for (const scopePart of ['lib/ui', 'SettingsWindow', 'WorkspacesWindow']) expect(text, `guard covers ${scopePart}`).toContain(scopePart);
  });

  it('ac27_d_no_fixed_widths_and_labels_ellipsize', () => {
    const rules = componentsSheet();
    const fixed: string[] = [];
    for (const r of rules) {
      for (const s of selectors(r)) {
        if (!['.btn', '.tab', '.utabs > button', '.seg > button', '.utabs>button', '.seg>button'].includes(s)) continue;
        for (const d of r.decls) if (d.prop === 'width' || d.prop === 'inline-size') fixed.push(`components.css:${d.line} ${s} ${d.prop}`);
      }
    }
    expect(fixed).toEqual([]);
    for (const sel of ['.tab', '.utabs > button', '.row']) {
      const compact = sel.replace(/\s+/g, '');
      const ellipsis = rules.some(
        (r) =>
          selectors(r).some((s) => s.replace(/\s+/g, '') === compact || s.replace(/\s+/g, '').startsWith(compact)) &&
          r.decls.some((d) => d.prop === 'text-overflow' && d.value.includes('ellipsis')),
      );
      expect(ellipsis, `${sel} ellipsizes`).toBe(true);
    }
  });

  it('ac27_d_cut_tab_label_has_a_title', async () => {
    await bootShop();
    await openRequest(ID.list, true);
    const tab = tabs().find((x) => x.textContent?.includes('List users'))!;
    expect(tab.getAttribute('title') === 'List users' || tab.querySelector('[title="List users"]') !== null).toBe(true);
  });
});

describe('removed modules', () => {
  it('ac29_c_removed_modules_have_no_importers', () => {
    const gone = [
      'common/Modal',
      'common/EmptyState',
      'common/Toasts',
      'common/CountBadge',
      'common/VirtualList',
      'common/Segmented',
      'stores/toasts',
      'env/EnvSwitchDialog',
    ];
    const files = [...uiSources('src', /\.(ts|svelte)$/), ...uiSources('tests', /\.(ts|svelte)$/)].filter(([p]) => !p.startsWith('tests/acceptance/m4r/'));
    const bad: string[] = [];
    for (const [p, src] of files) {
      for (const m of src.matchAll(/(?:from|import)\s*\(?\s*['"]([^'"]+)['"]/g)) {
        const hit = gone.find((g) => m[1].endsWith(g) || m[1].endsWith(`${g}.svelte`) || m[1].endsWith(`${g}.ts`));
        if (hit) bad.push(`${p}:${lineOf(src, m.index ?? 0)} ${m[1]}`);
      }
    }
    expect(bad).toEqual([]);
  });
});
