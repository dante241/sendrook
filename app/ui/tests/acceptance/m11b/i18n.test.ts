// i18n of the plugin strings. Every contract key is in en and vi with the en text the contract gives, and
// vi differs from en for every string with letters. Every plugin error and warning code has its
// `errors.ftl` key. The `.ftl` files have no em dash, every select closer is indented, and the two
// selects choose on their contract variable. The new Svelte sources have no hard-coded text, and the
// edited ones do not spell out the new strings.
//
// | Clause  | Tests |
// | AC-35.a | ac35_a_* (`cargo test -p sendrook-i18n` and `vitest run src/lib/i18n` run in the gate) |
// | AC-35.b | ac35_b_* |
// | AC-35.c | ac35_c_* (the app's own `no-hardcoded` guard runs in the gate) |

import { describe, expect, it } from 'vitest';
import { SOURCES } from '../design-css';
import { localeSources } from '../harness';
import { mustRead } from '../m4r/helpers';
import { tr } from './helpers';

function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

/** Contract keys per file with args and the en text of the contract (`null` = text not fixed). */
const CONTRACT: Record<string, Record<string, [Record<string, string>, string | null]>> = {
  extensions: {
    'extensions-section-plugins': [{}, 'Plugins'],
    'extensions-badge-new': [{}, 'new'],
    'extensions-badge-off': [{}, 'off'],
    'extensions-plugin-subtitle': [{ version: '1.2.0', file: 'cognito-auth.wasm' }, 'Plugin · WASM · 1.2.0 · cognito-auth.wasm'],
    'extensions-plugin-remove': [{}, 'Remove'],
    'extensions-plugin-remove-title': [{ name: 'Cognito Auth' }, 'Remove “Cognito Auth”?'],
    'extensions-plugin-remove-body': [{}, 'Sendrook moves the plugin files to the Trash. Requests that use its auth type stop sending until it is installed again.'],
    'extensions-plugin-asks': [{}, 'This plugin asks for'],
    'extensions-plugin-asks-caption': [{}, 'Plugins run in a sandbox with no file or process access. You can change this later.'],
    'extensions-plugin-network': [{}, 'Send requests through Sendrook'],
    'extensions-plugin-variables': [{}, 'Read and write variables'],
    'extensions-plugin-variables-caption': [{}, 'Only variables it creates, prefixed'],
    'extensions-plugin-secrets': [{}, 'Read secret variables'],
    'extensions-plugin-secrets-caption': [{}, 'Values of secret variables in the current environment'],
    'extensions-plugin-decline': [{}, 'Don’t Enable'],
    'extensions-plugin-approve': [{}, 'Approve and Enable'],
    'extensions-plugin-provides': [{}, 'Provides'],
    'extensions-plugin-provides-auth': [{ label: 'Amazon Cognito' }, 'Auth type “Amazon Cognito”'],
    'extensions-plugin-provides-function': [{ name: 'faker.name' }, 'Template function faker.name'],
    'extensions-plugin-provides-importer': [{ label: 'Thunder Client' }, 'Importer “Thunder Client”'],
    'extensions-plugin-provides-theme': [{ name: 'Aurora' }, 'Theme “Aurora”'],
    'extensions-plugin-limits': [{}, 'Limits'],
    'extensions-plugin-limits-value': [{ seconds: '5', megabytes: '64' }, '5 s per call · 64 MB memory'],
    'extensions-plugin-source': [{}, 'Source'],
    'extensions-plugin-themes': [{}, 'Themes'],
    'extensions-install-files': [{}, 'Files…'],
    'extensions-install-folder': [{}, 'Folder…'],
    'extensions-plugin-file-title': [{}, 'Install Plugin or Theme'],
    'extensions-plugin-folder-title': [{}, 'Install Plugin Folder'],
    'extensions-plugin-replace-title': [{ name: 'Const Auth', old: '1.0.0', new: '1.1.0' }, 'Replace “Const Auth” 1.0.0 with 1.1.0?'],
    'extensions-plugin-replace-body': [{ widens: 'true' }, 'The new version asks for more permissions. Review them before it runs again.'],
    'extensions-plugin-replace': [{}, 'Replace'],
  },
  auth: {
    'auth-type-plugin': [{ label: 'Amazon Cognito' }, 'Amazon Cognito (Plugin)'],
    'auth-type-plugin-missing': [{ plugin: 'cognito-auth', auth_type: 'cognito' }, 'cognito-auth · cognito (not installed)'],
    'auth-plugin-banner': [{ state: 'missing', plugin: 'cognito-auth' }, 'Plugin cognito-auth is not installed. Requests with this auth stop before sending.'],
    'auth-plugin-banner-open': [{}, 'Open Extensions'],
  },
  import: {
    'import-format-plugin': [{ label: 'Thunder Client' }, 'Thunder Client (plugin)'],
  },
};

/** Codes of › Mã with the en sentence of the contract, for `ARGS`. */
const ARGS = {
  file: 'plugin.json', reason: 'json', abi: '2', export: 'sr_auth', import: 'wasi.fd_write', path: '/p/link.wasm', bytes: '20', max: '10',
  plugin: 'auth-const', prefix: 'demo', name: 'faker.name', auth_type: 'token', message: 'bad creds', ms: '200', permission: 'network', target: 'evil.test',
};

const CODES: Record<string, string> = {
  'plugin.manifest_missing': 'No plugin manifest was found in plugin.json.',
  'plugin.manifest_invalid': 'The plugin manifest in plugin.json is not valid (json).',
  'plugin.abi_unsupported': 'This plugin needs plugin interface version 2, which this Sendrook does not support.',
  'plugin.export_missing': 'The plugin does not provide sr_auth.',
  'plugin.import_unknown': 'The plugin asks for wasi.fd_write, which plugins cannot use.',
  'plugin.invalid_module': 'The plugin file is not a valid WebAssembly module (json).',
  'plugin.path_unsafe': '/p/link.wasm is a link or not a regular file and cannot be installed.',
  'plugin.too_large': 'plugin.json is too large (20 bytes, at most 10).',
  'plugin.exists': 'A plugin with id auth-const is already installed.',
  'plugin.no_store': 'Plugins cannot be installed: there is no settings folder.',
  'plugin.prefix_taken': 'Variable prefix demo is already used by plugin auth-const.',
  'plugin.function_taken': 'Template function faker.name is already provided by plugin auth-const.',
  'plugin.not_installed': 'Plugin auth-const is not installed.',
  'plugin.disabled': 'Plugin auth-const is not enabled.',
  'plugin.approval_required': 'Review the permissions of plugin auth-const before enabling it.',
  'plugin.auth_type_missing': 'Plugin auth-const has no auth type token.',
  'plugin.failed': 'Plugin auth-const failed: bad creds',
  'plugin.abi': 'Plugin auth-const returned data Sendrook cannot read (json).',
  'plugin.timeout': 'Plugin auth-const did not finish within 200 ms.',
  'plugin.memory': 'Plugin auth-const needed more than 10 bytes of memory.',
  'plugin.cancelled': 'Plugin auth-const was cancelled.',
  'plugin.trap': 'Plugin auth-const stopped with an error (json).',
  'plugin.network_limit': 'Plugin auth-const sent more than 10 requests in one call.',
  'plugin.permission_denied': 'Plugin auth-const was not allowed to use network (evil.test).',
  'plugin.function_unknown': 'No enabled plugin provides the template function faker.name.',
  'plugin.changed': 'Plugin auth-const changed on disk; review its permissions again.',
  'plugin.missing': 'The files of plugin auth-const are missing or damaged.',
};

const codeKey = (code: string) => code.replace('.', '-');
const hasLetters = (s: string) => /\p{L}/u.test(s);

describe('AC-35.a keys', () => {
  it('ac35_a_every_contract_key_is_in_its_file_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, table] of Object.entries(CONTRACT)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of Object.keys(table)) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
  });

  it('ac35_a_contract_en_texts', () => {
    for (const table of Object.values(CONTRACT)) for (const [k, [args, en]] of Object.entries(table)) if (en !== null) expect(tr('en', k, args), k).toBe(en);
    expect(tr('en', 'extensions-plugin-replace-body', { widens: 'false' })).toBe('Its permissions stay approved.');
    expect(tr('en', 'auth-plugin-banner', { state: 'disabled', plugin: 'cognito-auth' })).toBe('Plugin cognito-auth is not enabled. Requests with this auth stop before sending.');
  });

  it('ac35_a_vi_differs_from_en_for_every_new_string', () => {
    for (const table of Object.values(CONTRACT)) {
      for (const [k, [args]] of Object.entries(table)) {
        const en = tr('en', k, args);
        if (hasLetters(en)) expect(tr('vi', k, args), k).not.toBe(en);
      }
    }
    for (const widens of ['true', 'false']) expect(tr('vi', 'extensions-plugin-replace-body', { widens })).not.toBe(tr('en', 'extensions-plugin-replace-body', { widens }));
    for (const state of ['missing', 'disabled'])
      expect(tr('vi', 'auth-plugin-banner', { state, plugin: 'x' })).not.toBe(tr('en', 'auth-plugin-banner', { state, plugin: 'x' }));
  });

  it('ac35_a_en_and_vi_extensions_ftl_have_the_same_keys', () => {
    const en = keys(mustRead('locales/en/extensions.ftl')).sort();
    expect(keys(mustRead('locales/vi/extensions.ftl')).sort()).toEqual(en);
  });

  it('ac35_a_every_plugin_code_has_its_errors_ftl_key_en_text_and_vi_translation', () => {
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

describe('AC-35.b Fluent files', () => {
  const FILES = ['extensions', 'auth', 'import', 'errors'];

  it('ac35_b_no_em_dash_in_any_locale_file', () => {
    for (const [path, text] of Object.entries(localeSources())) {
      if (!/\/locales\/(en|vi)\//.test(path)) continue;
      expect(text.includes('—'), `${path} has an em dash`).toBe(false);
    }
  });

  it('ac35_b_select_closers_are_indented', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of FILES) {
        const lines = mustRead(`locales/${lang}/${file}.ftl`).split('\n');
        const bad = lines.map((l, i) => [l, i + 1] as const).filter(([l]) => /^\}/.test(l));
        expect(bad.map(([, n]) => n), `${lang}/${file}.ftl closers at column 0`).toEqual([]);
      }
    }
  });

  it('ac35_b_selects_choose_on_their_variable', () => {
    const select = (file: string, key: string, variable: string) => {
      for (const lang of ['en', 'vi']) {
        const lines = mustRead(`locales/${lang}/${file}.ftl`).split('\n');
        const at = lines.findIndex((l) => new RegExp(`^${key}\\s*=`).test(l));
        expect(at, `${lang}/${file}.ftl has ${key}`).toBeGreaterThanOrEqual(0);
        expect(lines.slice(at, at + 6).join('\n'), `${lang} ${key} selects on $${variable}`).toMatch(new RegExp(`\\{\\s*\\$${variable}\\s*->`));
      }
    };
    select('extensions', 'extensions-plugin-replace-body', 'widens');
    select('auth', 'auth-plugin-banner', 'state');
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

const NEW_SOURCES = ['lib/components/extensions/PluginDetail.svelte', 'lib/components/extensions/PluginPermissions.svelte', 'lib/components/extensions/PluginInfoCard.svelte'];

describe('AC-35.c no hard-coded text', () => {
  it('ac35_c_new_plugin_sources_have_no_hard_coded_text_and_no_em_dash', () => {
    for (const p of NEW_SOURCES) {
      const src = SOURCES[p];
      expect(src, `app/ui/src/${p}`).toBeDefined();
      expect(src.includes('—'), `${p} has an em dash`).toBe(false);
      expect(hardcoded(src), `${p} hard-coded text`).toEqual([]);
    }
  });

  it('ac35_c_edited_sources_do_not_spell_out_the_new_strings', () => {
    const literals = [
      'This plugin asks for',
      'Approve and Enable',
      'Don’t Enable',
      'Send requests through Sendrook',
      'Read secret variables',
      'per call',
      'Install Plugin',
      '(Plugin)',
      '(plugin)',
      'not installed',
      'Open Extensions',
    ];
    const edited = Object.entries(SOURCES).filter(
      ([p]) =>
        p.endsWith('.svelte') &&
        (p.startsWith('lib/components/extensions/') ||
          p.startsWith('lib/components/auth/') ||
          p.startsWith('lib/components/import/') ||
          p === 'lib/ui/Card.svelte' ||
          p === 'ExtensionsWindow.svelte'),
    );
    expect(edited.length).toBeGreaterThan(0);
    for (const [path, src] of edited) {
      const markup = src.replace(/<!--[\s\S]*?-->/g, '').replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, '');
      for (const l of literals) expect(markup.includes(l), `${path} spells out "${l}"`).toBe(false);
    }
  });
});
