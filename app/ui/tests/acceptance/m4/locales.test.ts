// AC-14.f: every new UI string is a Fluent key present in en and vi (new files `import.ftl`
// / `export.ftl` at parity, new sidebar/palette keys in both languages, D10 codes in
// `errors.ftl`), and the Import / snippet components hold no visible literal text and no
// hardcoded colours.

import { describe, expect, it } from 'vitest';
import { hasKey, trCode } from '../m2/helpers';
import { expectLocaleParity } from '../m3b/helpers';

const components = import.meta.glob('../../../src/lib/components/{import,export}/*.svelte', {
  query: '?raw',
  import: 'default',
  eager: true,
}) as Record<string, string>;

const NEW_KEYS = [
  'import-title',
  'import-pick',
  'import-text-label',
  'import-preview-text',
  'import-commit',
  'import-cancel',
  'import-count-collections',
  'import-count-folders',
  'import-count-requests',
  'import-count-environments',
  'import-count-globals',
  'import-count-examples',
  'import-done',
  'import-undo',
  'import-undo-env-kept',
  'export-snippet-title',
  'export-copy',
  'export-copied',
  'export-warnings-title',
  'export-done',
  'export-format-postman',
  'export-format-openapi3',
  'export-format-har',
  'sidebar-import',
  'sidebar-copy-snippet',
  'sidebar-export',
  'palette-cmd-import-open',
  'palette-cmd-request-code',
];

const LANG_IDS = [
  'curl',
  'httpie',
  'wget',
  'rust-reqwest',
  'js-fetch',
  'python-requests',
  'go-nethttp',
  'php',
  'java',
  'csharp',
  'swift',
  'kotlin',
];

const UI_CODES = ['import.json', 'import.unknown_format', 'import.auth_unsupported', 'export.header_unsupported', 'export.write'];

/** Markup with `<script>`/`<style>` blocks and every `{…}` expression removed. */
function markupOnly(src: string): string {
  const noBlocks = src.replace(/<script[\s\S]*?<\/script>/g, '').replace(/<style[\s\S]*?<\/style>/g, '');
  let out = '';
  let depth = 0;
  for (const c of noBlocks) {
    if (c === '{') depth++;
    else if (c === '}') depth = Math.max(0, depth - 1);
    else if (depth === 0) out += c;
  }
  return out;
}

describe('AC-14.f locales and literals', () => {
  it('ac14_f import.ftl and export.ftl exist with the same ids in en and vi', () => {
    expectLocaleParity('import.ftl');
    expectLocaleParity('export.ftl');
  });

  it('ac14_f every new UI key exists in en and vi', () => {
    const keys = [...NEW_KEYS, ...LANG_IDS.map((id) => `export-lang-${id}`)];
    for (const lang of ['en', 'vi'] as const) {
      const missing = keys.filter((k) => !hasKey(lang, k));
      expect(missing, `${lang} lacks`).toEqual([]);
    }
  });

  it('ac14_f D10 codes shown in the UI translate in both languages', () => {
    for (const code of UI_CODES) {
      for (const lang of ['en', 'vi'] as const) {
        const key = code.replaceAll('.', '-');
        expect(hasKey(lang, key), `${lang} ${key}`).toBe(true);
        // Superset of the D10 args these codes carry (`import.json` → line/column, …).
        const args = { line: '3', column: '5', kind: 'ntlm', location: 'Shop API / Login', lang: 'java', name: 'Host', path: '/out/x.json' };
        expect(trCode(lang, code, args)).not.toBe(key);
      }
    }
  });

  it('ac14_f import/export components have no visible literal text and no hardcoded colours', () => {
    const files = Object.keys(components);
    expect(files.some((f) => f.includes('/import/'))).toBe(true);
    expect(files.some((f) => f.includes('/export/'))).toBe(true);
    for (const [file, src] of Object.entries(components)) {
      const markup = markupOnly(src);
      const text = markup.replace(/<[^>]*>/g, ' ').replace(/&[a-z]+;/g, ' ');
      expect(text.match(/\p{L}{2,}/gu) ?? [], `${file}: visible literal text`).toEqual([]);
      const attrs = markup.match(/\b(placeholder|title|aria-label|alt|label)="[^"]*\p{L}{2,}[^"]*"/gu) ?? [];
      expect(attrs, `${file}: literal attribute text`).toEqual([]);
      const colours = src.match(/#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(|\boklch\(/g) ?? [];
      expect(colours, `${file}: hardcoded colours`).toEqual([]);
    }
  });
});
