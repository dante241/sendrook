// TS template tokenizer matches the Rust tokenizer on the shared fixture (AC-09.b).
// Offsets are UTF-16 code units of the JS string; the tokenizer only classifies spans, never interpolates.

import { describe, expect, it } from 'vitest';

type Fs = { readFileSync(path: string, encoding: 'utf8'): string };
// Shared with `sendrook_template::tokenize` (Rust); read from disk via a path relative to this file.
const fs = (globalThis as unknown as { process: { getBuiltinModule(id: string): unknown } }).process.getBuiltinModule(
  'node:fs',
) as Fs;
// jsdom's import.meta.url is not a file: URL, so resolve via its pathname (as foundation.test.ts does).
const here = decodeURIComponent(new URL(import.meta.url).pathname).replace(/^\/([A-Za-z]:)/, '$1');
const fixturePath = here.replace(/[^/]+$/, '../../../../crates/template/tests/fixtures/tokens.json');

type FixtureToken = { kind: string; name: string; start: number; end: number };
type FixtureCase = { input: string; tokens: FixtureToken[] };
const CASES = JSON.parse(fs.readFileSync(fixturePath, 'utf8')) as FixtureCase[];

async function tokenize(text: string) {
  const { tokenizeTemplate } = await import('./template-tokens');
  return tokenizeTemplate(text);
}

describe('AC-09.b shared tokenizer fixture', () => {
  it('ac09_b_fixture_covers_required_cases', () => {
    const inputs = CASES.map((c) => c.input);
    expect(inputs.length).toBeGreaterThanOrEqual(20);
    for (const exact of [
      '{{}}',
      '{{$uuid}}',
      '{{process.env.HOME}}',
      '{{response("Login").body.token}}',
      '{{response("A/B", "expired:5").header("X")}}',
      '{{{{x}}}}',
    ]) {
      expect(inputs, exact).toContain(exact);
    }
    const has = (label: string, pred: (s: string) => boolean) =>
      expect(inputs.some(pred), label).toBe(true);
    has('non-ASCII', (s) => /[^\x00-\x7F]/u.test(s) && !/\p{Extended_Pictographic}/u.test(s));
    has('emoji', (s) => /\p{Extended_Pictographic}/u.test(s));
    has('spaced {{ x }}', (s) => /\{\{ +[A-Za-z_]\w* +\}\}/.test(s));
    has('unclosed {{x', (s) => /\{\{[^}]*$/.test(s) && !s.includes('}}'));
  });

  it.each(CASES.map((c) => [JSON.stringify(c.input), c] as const))('ac09_b_tokenizes %s', async (_label, c) => {
    const tokens = await tokenize(c.input);
    expect(tokens.map(({ kind, name, start, end }) => ({ kind, name, start, end }))).toEqual(c.tokens);
  });
});
