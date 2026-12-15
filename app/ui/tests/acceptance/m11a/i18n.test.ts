// i18n of the themes and templates strings. Every contract key is in en and vi, en has the sentence the
// contract gives, and vi differs from en for every string with letters. Every new error and warning code
// has its `errors.ftl` key. The `.ftl` files have no em dash, and every select closer is indented. The
// new Svelte sources have no hard-coded text, and the edited ones do not spell out the new strings.
//
// | Clause  | Tests |
// | AC-28.a | ac28_a_* (`cargo test -p sendrook-i18n` and `vitest run src/lib/i18n` run in the gate) |
// | AC-28.b | ac28_b_* |
// | AC-28.c | ac28_c_* (the app's own `no-hardcoded` guard runs in the gate) |

import { describe, expect, it } from 'vitest';
import { SOURCES } from '../design-css';
import { localeSources } from '../harness';
import { mustRead } from '../m4r/helpers';
import { tr } from './helpers';

/** Message ids of a Fluent text (attributes and continuation lines skipped). */
function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

/** Message ids of every `<lang>/*.ftl`. */
function allKeys(lang: string): Set<string> {
  const out = new Set<string>();
  for (const [path, text] of Object.entries(localeSources())) if (path.includes(`/locales/${lang}/`)) for (const k of keys(text)) out.add(k);
  return out;
}

/** Contract keys with the en text the contract states (`null` = text not fixed by the contract). */
const CONTRACT: Record<string, Record<string, string | null>> = {
  settings: {
    'settings-theme': 'Appearance',
    'settings-color-theme': 'Theme',
    'settings-color-theme-caption': 'Installed from a theme file or plugin',
    'settings-color-theme-manage': 'Manage…',
    'settings-theme-forced': null,
  },
  menu: { 'menu-window-extensions': null },
  palette: {
    'palette-cmd-extensions-open': null,
    'palette-cmd-template-save': null,
    'palette-cmd-snippet-save-body': null,
    'palette-cmd-snippet-insert': null,
    'palette-group-templates': 'Templates',
  },
  sidebar: {
    'new-menu-template': null,
    'new-menu-template-none': 'No Templates',
    'new-menu-template-manage': 'Manage Templates…',
    'ctx-new-template': null,
    'ctx-save-template': 'Save as Template…',
  },
  editor: {
    'editor-kv-menu-save-snippet': 'Save Headers as Snippet…',
    'editor-kv-menu-insert-snippet': 'Insert Snippet',
  },
};

/** Key prefixes the contract reserves per file; each has at least one key. */
const PREFIXES: Record<string, string[]> = {
  sidebar: ['sidebar-save-template-'],
  editor: ['editor-kv-menu-insert-snippet', 'editor-snippet-'],
  extensions: ['extensions-'],
};

/** Codes of › Mã with the en sentence of the contract, for the args below. */
const ARGS = {
  line: '1', column: '10', schema: 'sendrook.theme/2', bytes: '65537', max: '65536', id: 'file:frost',
  variant: 'light', key: 'bg-2', value: 'url(x)', pair: 'fg/bg', ratio: '1.3', file: 'x.sendrook-theme.json',
  path: 'templates/x.req.yaml', name: 'Orders page', location: 'header Authorization',
};

const CODES: Record<string, string> = {
  'color_theme.syntax': 'The theme file is not valid JSON (line 1, column 10).',
  'color_theme.schema_unsupported': 'This theme file uses an unsupported format: sendrook.theme/2.',
  'color_theme.name_missing': 'The theme file has no name.',
  'color_theme.no_variant': 'The theme file has neither a light nor a dark version.',
  'color_theme.too_large': 'The theme file is too large (65537 bytes, at most 65536).',
  'color_theme.not_found': 'Theme file:frost is not installed.',
  'color_theme.builtin_readonly': 'Built-in themes cannot be removed.',
  'color_theme.no_store': 'Themes cannot be installed: there is no settings folder.',
  'color_theme.unknown_key': 'Unknown colour “bg-2” in the light version was ignored.',
  'color_theme.invalid_color': 'Colour “bg-2” in the light version is not valid (url(x)) and was ignored.',
  'color_theme.invalid_font': 'Font “bg-2” in the light version is not valid and was ignored.',
  'color_theme.low_contrast': 'Text may be hard to read in the light version (fg/bg, contrast 1.3:1).',
  'color_theme.missing': 'The chosen theme file:frost is missing or invalid; Sendrook Default is used.',
  'color_theme.file_skipped': 'Theme file x.sendrook-theme.json could not be read and was skipped.',
  'request_template.not_found': 'Template templates/x.req.yaml does not exist.',
  'request_template.path_invalid': 'templates/x.req.yaml is not a template file in this workspace.',
  'request_template.exists': 'A template named “Orders page” already exists.',
  'request_template.name_invalid': '“Orders page” cannot be used as a template name.',
  'request_template.snippet_empty': 'Snippet “Orders page” has no headers and no body.',
  'request_template.not_request': 'templates/x.req.yaml is a snippet, not a request template.',
  'request_template.no_headers': 'Snippet templates/x.req.yaml has no headers to insert.',
  'request_template.parse': 'Template templates/x.req.yaml could not be read.',
  'request_template.credential_dropped': 'The value of header Authorization was left out of the template.',
};

const codeKey = (code: string) => code.replace('.', '-');

/** Generic args so messages with placeables format in both languages. */
const ANY = {
  ...ARGS,
  mode: 'dark',
  count: 2,
  workspace: 'Shop',
  kind: 'request',
  modes: 'both',
  source: 'Built-in',
  author: 'Ada',
  // The M11B plugin keys of `extensions.ftl`.
  version: '1.2.0',
  file: 'a.wasm',
  label: 'Auth',
  seconds: 5,
  megabytes: 64,
  old: '1.0.0',
  new: '1.1.0',
  widens: 'false',
};

/** The new contract keys present in en, the reserved prefixes and `extensions.ftl` included. */
function newKeys(): string[] {
  const en = allKeys('en');
  const fixed = Object.values(CONTRACT).flatMap((t) => Object.keys(t));
  const prefixed = Object.values(PREFIXES)
    .flat()
    .flatMap((p) => [...en].filter((k) => k.startsWith(p)));
  return [...new Set([...fixed, ...prefixed, ...keys(mustRead('locales/en/extensions.ftl'))])];
}

const hasLetters = (s: string) => /\p{L}/u.test(s);

describe('AC-28.a keys', () => {
  it('ac28_a_every_contract_key_is_in_its_file_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, table] of Object.entries(CONTRACT)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of Object.keys(table)) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
      for (const [file, prefixes] of Object.entries(PREFIXES)) {
        const have = keys(mustRead(`locales/${lang}/${file}.ftl`));
        for (const p of prefixes) expect(have.some((k) => k.startsWith(p)), `${lang}/${file}.ftl has a ${p}* key`).toBe(true);
      }
    }
  });

  it('ac28_a_contract_en_texts', () => {
    for (const table of Object.values(CONTRACT)) for (const [k, v] of Object.entries(table)) if (v !== null) expect(tr('en', k), k).toBe(v);
    expect(tr('en', 'settings-theme-forced', { mode: 'dark', name: 'Nord' })).toContain('only a dark version');
  });

  it('ac28_a_en_and_vi_extensions_ftl_have_the_same_keys', () => {
    const en = keys(mustRead('locales/en/extensions.ftl')).sort();
    const vi = keys(mustRead('locales/vi/extensions.ftl')).sort();
    expect(en.length).toBeGreaterThan(0);
    expect(vi).toEqual(en);
    expect(en.every((k) => k.startsWith('extensions-')), 'every extensions.ftl key starts with extensions-').toBe(true);
  });

  it('ac28_a_every_new_key_is_in_vi_and_differs_from_en', () => {
    const vi = allKeys('vi');
    for (const k of newKeys()) {
      expect(vi.has(k), `vi lacks ${k}`).toBe(true);
      const en = tr('en', k, ANY);
      if (hasLetters(en)) expect(tr('vi', k, ANY), k).not.toBe(en);
    }
  });

  it('ac28_a_every_new_code_has_its_errors_ftl_key_with_the_contract_en_text_and_a_vi_translation', () => {
    for (const lang of ['en', 'vi']) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of Object.keys(CODES)) expect(have.has(codeKey(code)), `${lang}/errors.ftl lacks ${codeKey(code)}`).toBe(true);
    }
    for (const [code, en] of Object.entries(CODES)) {
      expect(tr('en', codeKey(code), ARGS), code).toBe(en);
      expect(tr('vi', codeKey(code), ARGS), code).not.toBe(en);
    }
  });
});

describe('AC-28.b Fluent files', () => {
  const FILES = ['extensions', 'settings', 'menu', 'palette', 'sidebar', 'editor', 'errors'];

  it('ac28_b_no_em_dash_in_any_locale_file', () => {
    for (const [path, text] of Object.entries(localeSources())) {
      if (!/\/locales\/(en|vi)\//.test(path)) continue;
      expect(text.includes('—'), `${path} has an em dash`).toBe(false);
    }
  });

  it('ac28_b_select_closers_are_indented', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of FILES) {
        const lines = mustRead(`locales/${lang}/${file}.ftl`).split('\n');
        const bad = lines.map((l, i) => [l, i + 1] as const).filter(([l]) => /^\}/.test(l));
        expect(bad.map(([, n]) => n), `${lang}/${file}.ftl closers at column 0`).toEqual([]);
      }
    }
  });

  it('ac28_b_settings_theme_forced_selects_on_mode', () => {
    for (const lang of ['en', 'vi']) {
      const src = mustRead(`locales/${lang}/settings.ftl`);
      const at = src.split('\n').findIndex((l) => /^settings-theme-forced\s*=/.test(l));
      expect(at, `${lang}/settings.ftl has settings-theme-forced`).toBeGreaterThanOrEqual(0);
      const body = src.split('\n').slice(at, at + 6).join('\n');
      expect(body, `${lang} settings-theme-forced selects on $mode`).toMatch(/\{\s*\$mode\s*->/);
    }
    expect(tr('en', 'settings-theme-forced', { mode: 'dark', name: 'Nord' })).not.toBe(tr('en', 'settings-theme-forced', { mode: 'light', name: 'Nord' }));
  });
});

// ---------------------------------------------------------------- hard-coded text

/** Drops `{…}` expressions and blocks, keeping what is outside them. */
function outsideBraces(s: string): string {
  let out = '';
  let depth = 0;
  for (const ch of s) {
    if (ch === '{') depth++;
    else if (ch === '}') depth = Math.max(0, depth - 1);
    else if (depth === 0) out += ch;
  }
  return out;
}

/** Literal user-facing text in a Svelte template: text nodes and text attributes with letters. */
function hardcoded(src: string): string[] {
  const markup = outsideBraces(
    src
      .replace(/<script[\s\S]*?<\/script>/g, '')
      .replace(/<style[\s\S]*?<\/style>/g, '')
      .replace(/<!--[\s\S]*?-->/g, ''),
  );
  const attrs = [...markup.matchAll(/\s(title|aria-label|placeholder|alt|label)="([^"]*)"/g)].filter((m) => /\p{L}/u.test(m[2])).map((m) => `${m[1]}="${m[2]}"`);
  const nodes = markup
    .replace(/<[^>]*>/g, '\n')
    .split('\n')
    .map((s) => s.trim())
    .filter((s) => /\p{L}/u.test(s));
  return [...attrs, ...nodes];
}

const NEW_SOURCES = [
  'ExtensionsWindow.svelte',
  'lib/components/extensions/ExtSidebar.svelte',
  'lib/components/extensions/ThemeDetail.svelte',
  'lib/components/extensions/ThemeGallery.svelte',
  'lib/components/extensions/ThemeSwatch.svelte',
  'lib/components/extensions/ThemePreviewSheet.svelte',
  'lib/components/extensions/TemplateDetail.svelte',
];

describe('AC-28.c no hard-coded text', () => {
  it('ac28_c_new_extensions_sources_have_no_hard_coded_text_and_no_em_dash', () => {
    for (const p of NEW_SOURCES) expect(SOURCES[p], `app/ui/src/${p}`).toBeDefined();
    for (const [path, src] of Object.entries(SOURCES).filter(([p]) => p === 'ExtensionsWindow.svelte' || p.startsWith('lib/components/extensions/'))) {
      if (!path.endsWith('.svelte')) continue;
      expect(src.includes('—'), `${path} has an em dash`).toBe(false);
      expect(hardcoded(src), `${path} hard-coded text`).toEqual([]);
    }
  });

  it('ac28_c_edited_sources_do_not_spell_out_the_new_strings', () => {
    const literals = [
      'New from Template',
      'Manage Templates',
      'No Templates',
      'Save as Template',
      'Save Headers as Snippet',
      'Insert Snippet',
      'No Header Snippets',
      'Installed from a theme file or plugin',
      'has only a dark version',
      'Use Theme',
      'In Use',
      'Install from File',
      'Import Theme',
      'Open a workspace to manage its templates',
    ];
    const edited = Object.entries(SOURCES).filter(
      ([p]) =>
        p.endsWith('.svelte') &&
        (p.startsWith('lib/components/sidebar/') ||
          p.startsWith('lib/components/kv/') ||
          p.startsWith('lib/components/body/') ||
          p.startsWith('lib/components/settings/') ||
          p.startsWith('lib/components/extensions/') ||
          p === 'ExtensionsWindow.svelte'),
    );
    expect(edited.length).toBeGreaterThan(0);
    for (const [path, src] of edited) {
      const markup = src.replace(/<!--[\s\S]*?-->/g, '').replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, '');
      for (const l of literals) expect(markup.includes(l), `${path} spells out "${l}"`).toBe(false);
    }
  });
});
