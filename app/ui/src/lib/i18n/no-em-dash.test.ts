// Copy rule (AC-27.b): no em dash (U+2014) in any Fluent file, in any language.

import { describe, expect, it } from 'vitest';

const ftl = import.meta.glob('../../../../../locales/*/*.ftl', { query: '?raw', import: 'default', eager: true }) as Record<
  string,
  string
>;

/** `locales/<lang>/<file>.ftl:<line>` of every line holding an em dash. */
function emDashes(path: string, text: string): string[] {
  const file = path.replace(/^.*?locales\//, 'locales/');
  return text.split('\n').flatMap((line, i) => (line.includes('\u2014') ? [`${file}:${i + 1}`] : []));
}

describe('no em dash in the locales', () => {
  it('reads every locale file', () => {
    const paths = Object.keys(ftl);
    expect(paths.some((p) => p.includes('/locales/en/'))).toBe(true);
    expect(paths.some((p) => p.includes('/locales/vi/'))).toBe(true);
  });

  it('no line of any .ftl holds an em dash', () => {
    expect(Object.entries(ftl).flatMap(([p, t]) => emDashes(p, t))).toEqual([]);
  });

  it('reports the file and line of an em dash', () => {
    expect(emDashes('../../../../../locales/vi/cli.ftl', 'a = x\nb = x \u2014 y')).toEqual(['locales/vi/cli.ftl:2']);
    expect(emDashes('../../../../../locales/en/app.ftl', 'a = x - y, z \u2013 w')).toEqual([]);
  });
});
