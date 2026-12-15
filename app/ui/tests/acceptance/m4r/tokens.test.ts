// Design tokens of the macOS 26 pack: names and values in `tokens.css` (AC-01), WCAG contrast of
// the token matrix in light, dark and increased contrast (AC-02), and the system accent, motion,
// vibrancy and rem spacing rules (AC-03). Read from the sheets on disk with an independent
// cascade + colour reader (`./helpers`), never through the app's own guard.
//
// | Clause  | Tests |
// | AC-01.a | ac01_a_root_declares_every_pack_token, ac01_a_every_colour_token_has_a_dark_value |
// | AC-01.b | ac01_b_no_color_prefixed_token_left |
// | AC-01.c | ac01_c_every_var_reference_is_declared, ac01_c_an_undeclared_reference_is_reported_with_file_and_line |
// | AC-01.d | ac01_d_extension_tokens_declared |
// | AC-01.e | ac01_e_no_mockup_tokens_or_old_aliases |
// | AC-01.f | ac01_f_sample_values |
// | AC-01.g | ac01_g_codemirror_theme_uses_only_its_tokens |
// | AC-02.a | ac02_a_text_meets_4_5_on_every_background (light, dark) |
// | AC-02.b | ac02_b_field_and_check_borders_meet_3_to_1 |
// | AC-02.c | ac02_c_increased_contrast_matrix_sidebar_solid_separator_3_to_1 |
// | AC-02.d | ac02_d_adjusted_values_and_mockup_focus |
// | AC-02.e | ac02_e_a_too_light_dark_fg3_is_reported_as_fg3_on_bg_elev |
// | AC-02.f | ac02_f_parse_color_reads_hex_rgba_color_mix_transparent |
// | AC-02.g | ac02_g_non_text_exemptions_are_the_closed_list (+ field-border in ac02_b, sep in ac02_c) |
// | AC-02.h | ac02_h_selected_text_4_5_on_tint_and_apart_from_normal_text, ac02_h_every_selected_state_uses_the_one_style, ac02_h_sel_fg_as_fg_fails, ac02_h_system_accent_selected_text |
// | AC-03.a | ac03_a_system_accent_written_inline_without_color_prefix |
// | AC-03.b | ac03_b_low_contrast_accent_keeps_theme_focus |
// | AC-03.c | ac03_c_accent_variants_mix_accent_and_link_is_independent |
// | AC-03.d | ac03_d_reduced_motion_zeroes_durations_and_stops_animation |
// | AC-03.e | ac03_e_durations |
// | AC-03.f | ac03_f_macos_vibrancy_and_solid_sidebar_elsewhere |
// | AC-03.g | ac03_g_lengths_in_rem_and_zoom |

import { describe, expect, it } from 'vitest';
import { parseCss, selectors, varReferences, type Ctx, type Rule } from '../design-css';
import { Tokens, color, componentsSheet, hex, load, mustRead, over, ratio, repoFile, repoFiles, tokenSheet, uiSources, type Rgba } from './helpers';

const PACK = parseCss(mustRead('docs/design/sendrook-ui/tokens/mac.css'));
const packScope = (sel: string) =>
  new Set(PACK.filter((r) => selectors(r).includes(sel) && r.at.length === 0).flatMap((r) => r.decls.map((d) => d.prop).filter((p) => p.startsWith('--'))));

const MOCKUP = /^--(desk|mbar.*|sh-win|brand.*|r-win)$/;
// The "legacy aliases" block of mac.css (AC-01.e, D8: no aliases); `--ctl-edge`, `--field-edge` and
// `--accent-fg` come from it, not from the `--ctl-*`/`--field-*`/`--accent*` families of AC-01.a.
const OLD_ALIASES = /^--(win|fg2|get|code-.*|shadow-.*|ease-out|ctl-edge|field-edge|accent-fg)$/;

const NAMED = [
  '--bg', '--bg-2', '--bg-3', '--bg-sheet', '--bg-elev', '--bg-sidebar', '--bg-toolbar', '--bg-menu',
  '--fg', '--fg-2', '--fg-3', '--fg-ph', '--fg-on-accent', '--sep', '--sep-strong', '--sep-soft',
  '--fill-1', '--fill-2', '--fill-3', '--knob', '--focus', '--ok', '--ok-soft', '--warn', '--warn-soft',
  '--err', '--err-soft', '--var-fg', '--find', '--card', '--toast', '--font', '--mono', '--fast', '--normal', '--ease',
];
const FAMILY = /^--(ctl-|field-|check-|accent|m-|c-|env-|glass|sh-|tile-|r-|s\d|h-)/;

function declaredIn(rules: Rule[], pred: (sels: string[]) => boolean): Set<string> {
  return new Set(rules.filter((r) => pred(selectors(r)) && r.at.length === 0).flatMap((r) => r.decls.map((d) => d.prop)));
}

const rootDecls = () => declaredIn(tokenSheet(), (s) => s.includes(':root'));
const darkDecls = () => declaredIn(tokenSheet(), (s) => s.includes(':root[data-theme=dark]'));
const allDecls = () => new Set(tokenSheet().flatMap((r) => r.decls.map((d) => d.prop)));

function required(): string[] {
  const pack = [...packScope('.mac')].filter((t) => FAMILY.test(t) && !MOCKUP.test(t) && !OLD_ALIASES.test(t));
  return [...new Set([...NAMED, ...pack])];
}

// ---------------------------------------------------------------- AC-01

describe('token names', () => {
  it('ac01_a_root_declares_every_pack_token', () => {
    const root = rootDecls();
    const missing = required().filter((t) => !root.has(t));
    expect(missing, 'missing at :root').toEqual([]);
  });

  it('ac01_a_every_colour_token_has_a_dark_value', () => {
    const want = new Set(required());
    const dark = darkDecls();
    const packDark = [...packScope('.mac.dark')].filter((t) => want.has(t));
    expect(packDark.length).toBeGreaterThan(10);
    expect(packDark.filter((t) => !dark.has(t)), "missing under :root[data-theme='dark']").toEqual([]);
  });

  it('ac01_b_no_color_prefixed_token_left', () => {
    const needle = ['--col', 'or-'].join('');
    const hits = [...uiSources('src', /\.(ts|svelte|css|html)$/), ...uiSources('tests', /\.(ts|svelte|css)$/)]
      .filter(([, t]) => t.includes(needle))
      .map(([p]) => p);
    expect(hits).toEqual([]);
  });

  it('ac01_c_every_var_reference_is_declared', () => {
    const defined = allDecls();
    for (const v of ['--editor-font', '--editor-font-size', '--ui-zoom']) defined.add(v);
    const files = [
      ...uiSources('src', /\.svelte$/),
      ...uiSources('src/lib/cm', /\.ts$/),
      ...['src/lib/styles/base.css', 'src/lib/styles/components.css'].map((p) => [p, mustRead(`app/ui/${p}`)] as [string, string]),
    ];
    const bad: string[] = [];
    for (const [file, src] of files) {
      const local = new Set([...src.matchAll(/(--[a-zA-Z0-9_-]+)\s*:/g)].map((m) => m[1]));
      for (const ref of varReferences(file, src)) {
        if (defined.has(ref.name) || local.has(ref.name)) continue;
        if (ref.name.endsWith('-') && [...defined].some((d) => d.startsWith(ref.name))) continue;
        bad.push(`${ref.file}:${ref.line} ${ref.name}`);
      }
    }
    expect(bad).toEqual([]);
  });

  it('ac01_c_an_undeclared_reference_is_reported_with_file_and_line', () => {
    const name = ['--col', 'or-text'].join('');
    const refs = varReferences('lib/x/Bad.svelte', `<div></div>\n<style>\n  p { color: var(${name}); }\n</style>`);
    expect(refs.filter((r) => !allDecls().has(r.name)).map((r) => `${r.file}:${r.line} ${r.name}`)).toEqual([`lib/x/Bad.svelte:3 ${name}`]);
  });

  it('ac01_d_extension_tokens_declared', () => {
    const want = [
      '--m-head', '--m-options', '--st-3xx', '--c-bool', '--c-null', '--c-punct', '--c-comment', '--c-tag', '--c-attr',
      '--c-invalid', '--diff-ins', '--diff-del', '--find-current', '--var-bg', '--var-bad-fg', '--var-bad-bg',
      '--var-dyn-fg', '--var-leak-fg', '--badge-fg', '--badge-bg', '--dim', '--link', '--hairline', '--fs-small',
      '--fs-chrome', '--fs-mono', '--fs-title', '--z-menu', '--z-sheet', '--z-toast',
    ];
    const root = rootDecls();
    expect(want.filter((t) => !root.has(t))).toEqual([]);
  });

  it('ac01_e_no_mockup_tokens_or_old_aliases', () => {
    const bad = [...allDecls()].filter((t) => MOCKUP.test(t) || OLD_ALIASES.test(t));
    expect(bad).toEqual([]);
  });

  it('ac01_f_sample_values', () => {
    const light = new Tokens({ theme: 'light' });
    const dark = new Tokens({ theme: 'dark' });
    expect(hex(light.color('--bg'))).toBe('#FFFFFF');
    expect(hex(dark.color('--bg'))).toBe('#1E1E20');
    expect(hex(light.color('--m-get'))).toBe('#0B7A75');
  });

  it('ac01_g_codemirror_theme_uses_only_its_tokens', () => {
    const src = mustRead('app/ui/src/lib/cm/index.ts');
    // M7A D22: the selected completion row follows the kit `.menu` (`--accent` / `--fg-on-accent`).
    const allowed = new Set([
      '--bg', '--bg-2', '--fg', '--fg-2', '--sep', '--find', '--find-current', '--accent-tint', '--focus', '--err',
      '--accent', '--fg-on-accent',
      // M9A: spec lint markers and lines use the warning/error tokens (contrast-pinned in contrast.test.ts).
      '--warn', '--warn-soft', '--err-soft',
    ]);
    // AC-01.g lists colour tokens: references to layout and type tokens (hairline, spacing, radius, font,
    // shadow) are outside its list. A reference is colour-bearing when the token resolves to a colour.
    const light = new Tokens({ theme: 'light' });
    const isColour = (name: string) => {
      try {
        light.color(name);
        return true;
      } catch {
        return false;
      }
    };
    const used = varReferences('cm/index.ts', src).map((r) => r.name);
    const colours = used.filter(isColour);
    expect(colours.length).toBeGreaterThan(5);
    expect(colours.filter((n) => !allowed.has(n) && !n.startsWith('--c-'))).toEqual([]);
    const start = src.indexOf('HighlightStyle.define(');
    expect(start, 'HighlightStyle.define in cm/index.ts').toBeGreaterThanOrEqual(0);
    const block = src.slice(start, src.indexOf('])', start));
    const tagColours = [...block.matchAll(/color:\s*['"`]([^'"`]+)['"`]/g)].map((m) => m[1]);
    expect(tagColours.length).toBeGreaterThan(5);
    expect(tagColours.filter((c) => !/^var\(--c-[\w-]+\)$/.test(c) && c !== 'var(--err)')).toEqual([]);
  });
});

// ---------------------------------------------------------------- AC-02

const TEXT_BASE = ['--fg', '--fg-2', '--fg-3', '--fg-ph', '--link', '--ok', '--warn', '--err', '--var-fg'];

function textTokens(t: Tokens): string[] {
  const fam = [...t.map.keys()].filter((k) => /^--(m|c)-[\w-]+$/.test(k) && !/-(bg|soft)$/.test(k));
  return [...TEXT_BASE, ...fam];
}

/** Every backdrop of the D10 matrix as an opaque colour. */
function backdrops(t: Tokens): [string, Rgba][] {
  const out: [string, Rgba][] = ['--bg', '--bg-2', '--bg-3', '--bg-sheet', '--bg-toolbar'].map((b) => [b, t.solid(b)]);
  out.push(['--bg-sidebar', over(t.color('--bg-sidebar'), t.solid('--bg'))]);
  out.push(['--toast', over(t.color('--toast'), t.solid('--bg'))]);
  if (t.ctx.theme === 'dark') out.push(['--bg-elev', t.solid('--bg-elev')]);
  return out;
}

/** Text pairs under 4.5:1 as `<fg> on <bg> = ratio`. */
function textFailures(t: Tokens): string[] {
  const fails: string[] = [];
  const check = (fg: string, bgName: string, bg: Rgba) => {
    const r = ratio(t.color(fg), bg);
    if (r < 4.5) fails.push(`${fg} on ${bgName} = ${r.toFixed(2)}`);
  };
  for (const [name, bg] of backdrops(t)) for (const fg of textTokens(t)) check(fg, name, bg);
  const sidebar = over(t.color('--bg-sidebar'), t.solid('--bg'));
  check('--fg-ph', '--fill-2 on --bg-sidebar', over(t.color('--fill-2'), sidebar));
  check('--fg-ph', '--field-bg', over(t.color('--field-bg'), t.solid('--bg')));
  return fails;
}

function nonTextFailures(t: Tokens): string[] {
  const fails: string[] = [];
  for (const fg of ['--field-border', '--check-border']) {
    for (const bgName of ['--bg', '--bg-2', '--bg-sheet']) {
      const bg = t.solid(bgName);
      const r = ratio(over(t.color(fg), bg), bg);
      if (r < 3) fails.push(`${fg} on ${bgName} = ${r.toFixed(2)}`);
    }
  }
  return fails;
}

const THEMES: Ctx[] = [{ theme: 'light' }, { theme: 'dark' }];

describe('contrast', () => {
  it.each(THEMES)('ac02_a_text_meets_4_5_on_every_background ($theme)', (ctx) => {
    expect(textFailures(new Tokens(ctx))).toEqual([]);
  });

  it.each(THEMES)('ac02_b_field_and_check_borders_meet_3_to_1 ($theme)', (ctx) => {
    expect(nonTextFailures(new Tokens(ctx))).toEqual([]);
  });

  it.each(THEMES)('ac02_c_increased_contrast_matrix_sidebar_solid_separator_3_to_1 ($theme)', (ctx) => {
    for (const platform of ['macos', 'linux'] as const) {
      const t = new Tokens({ ...ctx, platform, contrastMore: true });
      expect(textFailures(t), platform).toEqual([]);
      expect(nonTextFailures(t), platform).toEqual([]);
      expect(t.color('--bg-sidebar').a, `--bg-sidebar opaque on ${platform}`).toBe(1);
      const bg = t.solid('--bg');
      expect(ratio(over(t.color('--sep'), bg), bg), '--sep on --bg').toBeGreaterThanOrEqual(3);
    }
  });

  it('ac02_d_adjusted_values_and_mockup_focus', () => {
    const light = new Tokens({ theme: 'light' });
    const dark = new Tokens({ theme: 'dark' });
    expect(hex(light.color('--fg-3'))).toBe('#6A6A6F');
    expect(hex(light.color('--fg-ph'))).toBe('#626268');
    expect(hex(dark.color('--fg-3'))).toBe('#A4A4AA');
    expect(hex(dark.color('--fg-ph'))).toBe('#A4A4AA');
    expect(hex(dark.color('--err'))).toBe('#FF7F75');
    expect(hex(dark.color('--link'))).toBe('#7AACFF');
    expect(hex(light.color('--focus'))).toBe('#0A64D6');
    expect(light.color('--focus').a).toBeCloseTo(0.38, 2);
    expect(hex(dark.color('--focus'))).toBe('#3C8CFF');
    expect(dark.color('--focus').a).toBeCloseTo(0.5, 2);
  });

  it('ac02_e_a_too_light_dark_fg3_is_reported_as_fg3_on_bg_elev', () => {
    const rules = [...tokenSheet(), ...parseCss(":root[data-theme='dark'] { --fg-3: #98989F; }")];
    const fails = textFailures(new Tokens({ theme: 'dark' }, rules));
    expect(fails.some((f) => f.startsWith('--fg-3 on --bg-elev'))).toBe(true);
  });

  it('ac02_f_parse_color_reads_hex_rgba_color_mix_transparent', async () => {
    const { parseColor } = await import('../design-css');
    const close = (a: Rgba, b: Rgba) => ['r', 'g', 'b', 'a'].every((k) => Math.abs(a[k as keyof Rgba] - b[k as keyof Rgba]) < 0.01);
    expect(close(parseColor('#FF7F75'), color('#FF7F75'))).toBe(true);
    expect(close(parseColor('rgba(0,0,0,.44)'), { r: 0, g: 0, b: 0, a: 0.44 })).toBe(true);
    expect(parseColor('transparent').a).toBe(0);
    const mixed = parseColor('color-mix(in srgb, #0A64D6 20%, transparent)');
    expect(mixed.a).toBeCloseTo(0.2, 2);
    expect(close(mixed, color('color-mix(in srgb, #0A64D6 20%, transparent)'))).toBe(true);
  });

  it('ac02_g_non_text_exemptions_are_the_closed_list', () => {
    const path = repoFiles('app/ui/src').find((p) => p.endsWith('styles/contrast.test.ts'));
    expect(path, 'contrast.test.ts').toBeDefined();
    const src = repoFile(`app/ui/src/${path}`)!;
    const m = src.match(/NON_TEXT_EXEMPT[^=]*=\s*\[([^\]]*)\]/);
    expect(m, 'NON_TEXT_EXEMPT list').not.toBeNull();
    const names = [...m![1].matchAll(/['"](--[\w-]+)['"]/g)].map((x) => x[1]).sort();
    expect(names).toEqual(['--ctl-border', '--sep', '--sep-soft', '--sep-strong']);
  });
});

// ---------------------------------------------------------------- AC-02.h

/** Opaque grounds of the selected style: panes, toolbar strip, sidebar and the segmented tracks on them. */
function selGrounds(t: Tokens): [string, Rgba][] {
  const bg = t.solid('--bg');
  const sidebar = over(t.color('--bg-sidebar'), bg);
  return [
    ['--bg', bg],
    ['--bg-2', t.solid('--bg-2')],
    ['--bg-toolbar', t.solid('--bg-toolbar')],
    ['--bg-sidebar', sidebar],
    ['--fill-2 on --bg-sidebar', over(t.color('--fill-2'), sidebar)],
    ['--fill-2 on --bg', over(t.color('--fill-2'), bg)],
  ];
}

/** Every way the selected style falls short of AC-02.h, one line each. */
function selFailures(t: Tokens): string[] {
  const fails: string[] = [];
  const fg = t.color('--sel-fg');
  for (const [name, ground] of selGrounds(t)) {
    const r = ratio(fg, over(t.color('--sel-bg'), ground));
    if (r < 4.5) fails.push(`--sel-fg on --sel-bg over ${name} = ${r.toFixed(2)}`);
  }
  const bg = t.solid('--bg');
  const apart = ratio(over(t.color('--sel-bg'), bg), bg);
  if (apart < 1.1) fails.push(`--sel-bg over --bg = ${apart.toFixed(2)} against --bg`);
  if (hex(fg) === hex(t.color('--fg'))) fails.push('--sel-fg is --fg');
  return fails;
}

describe('selected style', () => {
  it.each(THEMES)('ac02_h_selected_text_4_5_on_tint_and_apart_from_normal_text ($theme)', (ctx) => {
    for (const contrastMore of [false, true]) {
      for (const platform of ['macos', 'linux'] as const) {
        expect(selFailures(new Tokens({ ...ctx, platform, contrastMore })), `${platform} more=${contrastMore}`).toEqual([]);
      }
    }
    const t = new Tokens(ctx);
    expect(t.raw('--sel-bg')).toMatch(/var\(--accent(-tint)?\)/);
    expect(t.raw('--sel-fg')).toMatch(/color-mix\(.*var\(--accent\)/s);
  });

  it('ac02_h_every_selected_state_uses_the_one_style', () => {
    const kit = componentsSheet().filter((r) => r.at.length === 0);
    const last = (sel: string, prop: string) =>
      kit.filter((r) => selectors(r).includes(sel)).flatMap((r) => r.decls).filter((d) => d.prop === prop).at(-1)?.value;
    // Sidebar row, request tab, segmented controls: the tint.
    for (const sel of ['.row.on', '.tab.on', '.seg > .on']) {
      expect(last(sel, 'background'), sel).toBe('var(--sel-bg)');
      expect(last(sel, 'color'), sel).toBe('var(--sel-fg)');
      expect(last(sel, 'font-weight'), sel).toBe('var(--fw-semibold)');
    }
    // Section and response tabs (.utabs), the lowest level, are the lightest: the selected text over the
    // selection mark (3:1, see contrast.test.ts) as an underline, with no tint and no ring.
    expect(last('.utabs > button.on', 'color')).toBe('var(--sel-fg)');
    expect(last('.utabs > button.on', 'background')).toBeUndefined();
    expect(last('.utabs > button.on', 'box-shadow')).toBeUndefined();
    expect(last('.utabs > button.on::after', 'background')).toBe('var(--sel-mark)');
    expect(tokenSheet().flatMap((r) => r.decls.map((d) => d.prop))).toContain('--sel-mark');
    // A rename field inside a selected row keeps its own background and the normal text colour.
    const rename = parseCss(mustRead('app/ui/src/lib/components/sidebar/Sidebar.svelte').match(/<style[^>]*>([\s\S]*?)<\/style>/)![1])
      .filter((r) => selectors(r).includes('.rename'))
      .flatMap((r) => r.decls);
    expect(rename.find((d) => d.prop === 'color')?.value).toBe('var(--fg)');
    for (const theme of ['light', 'dark'] as const) {
      const t = new Tokens({ theme });
      expect(ratio(t.color('--fg'), over(t.color('--field-bg'), t.solid('--bg'))), theme).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('ac02_h_sel_fg_as_fg_fails', () => {
    for (const theme of ['light', 'dark'] as const) {
      const rules = [...tokenSheet(), ...parseCss(":root, :root[data-theme='dark'] { --sel-fg: var(--fg); }")];
      expect(selFailures(new Tokens({ theme }, rules)), theme).toContain('--sel-fg is --fg');
    }
  });

  it('ac02_h_system_accent_selected_text', async () => {
    for (const theme of ['light', 'dark'] as const) {
      for (const accent of [[255, 204, 0], [0, 122, 255], [255, 45, 85], [52, 199, 89], [140, 140, 140]] as [number, number, number][]) {
        const style = await applied(accent, theme);
        const fg = color(style.getPropertyValue('--sel-fg'));
        const tint = color(style.getPropertyValue('--accent-tint'));
        const bg = color(theme === 'light' ? '#FFFFFF' : '#1E1E20');
        expect(ratio(fg, over(tint, bg)), `${accent} ${theme}`).toBeGreaterThanOrEqual(4.5);
      }
    }
  });
});

// ---------------------------------------------------------------- AC-03

type Appearance = { accent: { r: number; g: number; b: number; a: number }; focus_ring: { r: number; g: number; b: number; a: number } };

async function applied(accent: [number, number, number], theme: 'light' | 'dark' = 'light'): Promise<CSSStyleDeclaration> {
  const { applyAppearance } = await load<{ applyAppearance(root: HTMLElement, a: Appearance | null): void }>('lib/styles/appearance.ts');
  const root = document.createElement('div');
  root.dataset.theme = theme;
  root.style.setProperty('--bg', theme === 'light' ? '#FFFFFF' : '#1E1E20');
  const c = { r: accent[0], g: accent[1], b: accent[2], a: 1 };
  // Attached, so its computed style carries the theme background like the real root element.
  document.body.append(root);
  try {
    applyAppearance(root, { accent: c, focus_ring: c });
  } finally {
    root.remove();
  }
  return root.style;
}

function inlineNames(style: CSSStyleDeclaration): string[] {
  return Array.from({ length: style.length }, (_, i) => style.item(i));
}

describe('system appearance and motion', () => {
  it('ac03_a_system_accent_written_inline_without_color_prefix', async () => {
    const blue = await applied([0, 102, 204]);
    expect(color(blue.getPropertyValue('--accent'))).toMatchObject({ r: 0, g: 0.4, b: 0.8 });
    expect(blue.getPropertyValue('--accent-tint')).not.toBe('');
    expect(blue.getPropertyValue('--fg-on-accent')).not.toBe('');
    // The ring is the accent at the mockup opacity: .38 on light, .5 on dark.
    const focus = color(blue.getPropertyValue('--focus'));
    expect([focus.r, focus.g, focus.b].map((x) => Math.round(x * 255))).toEqual([0, 102, 204]);
    expect(focus.a).toBeCloseTo(0.38, 2);
    const darkFocus = color((await applied([60, 140, 255], 'dark')).getPropertyValue('--focus'));
    expect([darkFocus.r, darkFocus.g, darkFocus.b].map((x) => Math.round(x * 255))).toEqual([60, 140, 255]);
    expect(darkFocus.a).toBeCloseTo(0.5, 2);
    expect(inlineNames(blue).filter((n) => n.startsWith(['--col', 'or-'].join('')))).toEqual([]);
    // Text on the accent is white whenever white reaches 3:1 on it (macOS system blue too), black only on a light accent.
    const WHITE = { r: 1, g: 1, b: 1, a: 1 };
    const BLACK = { r: 0, g: 0, b: 0, a: 1 };
    expect(color(blue.getPropertyValue('--fg-on-accent')), 'on blue').toMatchObject(WHITE);
    expect(color((await applied([0, 122, 255])).getPropertyValue('--fg-on-accent')), 'on system blue').toMatchObject(WHITE);
    expect(color((await applied([255, 204, 0])).getPropertyValue('--fg-on-accent')), 'on yellow').toMatchObject(BLACK);
  });

  it('ac03_b_low_contrast_accent_keeps_theme_focus', async () => {
    const yellow = await applied([255, 204, 0]);
    expect(yellow.getPropertyValue('--accent')).not.toBe('');
    expect(yellow.getPropertyValue('--focus')).toBe('');
  });

  it('ac03_c_accent_variants_mix_accent_and_link_is_independent', () => {
    for (const ctx of THEMES) {
      const t = new Tokens(ctx);
      for (const name of ['--accent-soft', '--accent-tint', '--accent-hover', '--accent-press']) {
        expect(t.raw(name), `${name} (${ctx.theme})`).toMatch(/color-mix\(.*var\(--accent\)/s);
      }
      const chain: string[] = [];
      let v = t.raw('--link');
      for (let i = 0; i < 10; i++) {
        chain.push(v);
        const m = v.match(/^var\((--[\w-]+)\)$/);
        if (!m) break;
        v = t.raw(m[1]);
      }
      expect(chain.join(' '), `--link (${ctx.theme})`).not.toMatch(/var\(--accent\b/);
    }
  });

  it('ac03_d_reduced_motion_zeroes_durations_and_stops_animation', () => {
    const t = new Tokens({ theme: 'light', reducedMotion: true });
    expect(t.value('--fast')).toBe('0ms');
    expect(t.value('--normal')).toBe('0ms');
    const reduce = componentsSheet().filter((r) => r.at.some((a) => /prefers-reduced-motion:\s*reduce/.test(a)));
    const decls = reduce.flatMap((r) => r.decls);
    expect(decls.some((d) => d.prop === 'animation' && /\bnone\b/.test(d.value))).toBe(true);
    expect(decls.some((d) => d.prop === 'transition' && /\bnone\b/.test(d.value))).toBe(true);
  });

  it('ac03_e_durations', () => {
    const t = new Tokens({ theme: 'light' });
    expect(t.value('--fast')).toBe('150ms');
    expect(t.value('--normal')).toBe('200ms');
  });

  it('ac03_f_macos_vibrancy_and_solid_sidebar_elsewhere', () => {
    const mac = new Tokens({ theme: 'light', platform: 'macos' });
    expect(mac.color('--bg-sidebar').a).toBeLessThan(1);
    expect(new Tokens({ theme: 'light', platform: 'linux' }).raw('--bg-sidebar')).toBe('var(--bg-2)');
    const sheets = ['tokens.css', 'base.css', 'components.css'].flatMap((f) => parseCss(mustRead(`app/ui/src/lib/styles/${f}`)));
    // The app background is painted through `--bg-app` (html, body and the app root use it).
    const transparentApp = sheets.some(
      (r) => r.selector.includes('platform-macos') && r.decls.some((d) => /^(background(-color)?|--bg-app)$/.test(d.prop) && d.value.trim() === 'transparent'),
    );
    expect(transparentApp, 'app background transparent under .platform-macos').toBe(true);
    const base = parseCss(mustRead('app/ui/src/lib/styles/base.css'));
    for (const sel of ['html', 'body']) {
      expect(base.some((r) => selectors(r).includes(sel) && r.decls.some((d) => /^background(-color)?$/.test(d.prop) && d.value === 'var(--bg-app)')), sel).toBe(true);
    }
  });

  it('ac03_g_lengths_in_rem_and_zoom', () => {
    const t = new Tokens({ theme: 'light' });
    const lengths = [...t.map.keys()].filter((k) => /^--(s\d+|h-[\w-]+|r-[\w-]+)$/.test(k) && k !== '--r-pill');
    expect(lengths.length).toBeGreaterThan(8);
    const notRem = lengths.filter((k) => !/^-?[\d.]+rem$/.test(t.value(k)) && t.value(k) !== '0');
    expect(notRem).toEqual([]);
    expect(t.value('--s2')).toBe('0.5rem');
    const zoom = 1.25;
    expect(parseFloat(t.value('--s2')) * 16 * zoom).toBe(10);
  });
});
