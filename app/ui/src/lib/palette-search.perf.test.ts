import { describe, expect, it } from 'vitest';
import { searchPalette, type PaletteRequest } from './palette-search';

const WORDS = [
  'users', 'orders', 'login', 'logout', 'profile', 'invoice', 'payment', 'refund', 'catalog',
  'product', 'search', 'session', 'token', 'webhook', 'report', 'export', 'import', 'settings',
  'account', 'billing', 'shipping', 'inventory', 'warehouse', 'customer', 'review', 'coupon',
];
const VERBS = ['Get', 'List', 'Create', 'Update', 'Delete', 'Patch', 'Sync', 'Archive'];

// Deterministic PRNG so every run measures the same data.
function rng(seed: number) {
  let s = seed >>> 0;
  return () => {
    s = (s * 1664525 + 1013904223) >>> 0;
    return s / 2 ** 32;
  };
}

function fitLength(text: string, min: number, max: number, pad: string): string {
  let out = text;
  while (out.length < min) out += pad;
  return out.slice(0, max);
}

function makeRequests(count: number): PaletteRequest[] {
  const rand = rng(42);
  const pick = <T>(xs: readonly T[]) => xs[Math.floor(rand() * xs.length)];
  return Array.from({ length: count }, (_, k) => {
    const nameWords = [pick(VERBS), pick(WORDS), pick(WORDS), pick(WORDS), pick(WORDS)];
    const nameLen = 20 + Math.floor(rand() * 61);
    const name = fitLength(`${nameWords.join(' ')} ${k}`, nameLen, nameLen, ` ${pick(WORDS)}`);
    const urlLen = 20 + Math.floor(rand() * 61);
    const url = fitLength(
      `https://api.example.com/v1/${pick(WORDS)}/${pick(WORDS)}/${k}`,
      urlLen,
      urlLen,
      `/${pick(WORDS)}`,
    );
    return { id: `req-${k}`, name, url, method: pick(['GET', 'POST', 'PUT', 'DELETE']), path: [] };
  });
}

const QUERIES = [
  'e', 'usr', 'login', 'lst ord', 'get users', 'pay', 'refnd', 'catalog prod', 'srch', 'tok',
  'hook', 'rpt exp', 'imp', 'settings acc', 'bill ship', 'inv wh', 'cust rev', 'coupon 12',
  'v1 users', 'zzzz',
];

describe('ac05_a palette search performance', () => {
  const requests = makeRequests(5000);

  it('ac05_a_generated_data_matches_shape', () => {
    expect(requests).toHaveLength(5000);
    for (const r of requests) {
      expect(r.name.length).toBeGreaterThanOrEqual(20);
      expect(r.name.length).toBeLessThanOrEqual(80);
      expect(r.url.length).toBeGreaterThanOrEqual(20);
      expect(r.url.length).toBeLessThanOrEqual(80);
    }
    expect(new Set(QUERIES).size).toBe(20);
  });

  it('ac05_a_p95_per_query_le_50ms_and_at_most_50_items', () => {
    // Warm-up (JIT) so the measurement reflects steady state.
    for (const q of QUERIES.slice(0, 3)) searchPalette(q, requests, []);
    // Each query is timed several times and stands for its median, so one scheduler hiccup under a
    // loaded machine does not become the p95.
    const RUNS = 5;
    const times: number[] = [];
    for (const q of QUERIES) {
      const runs: number[] = [];
      for (let r = 0; r < RUNS; r++) {
        const t0 = performance.now();
        const { items } = searchPalette(q, requests, []);
        runs.push(performance.now() - t0);
        expect(items.length).toBeLessThanOrEqual(50);
      }
      runs.sort((a, b) => a - b);
      times.push(runs[Math.floor(RUNS / 2)]);
    }
    times.sort((a, b) => a - b);
    const p95 = times[Math.ceil(times.length * 0.95) - 1];
    expect(p95).toBeLessThanOrEqual(50);
  });

  it('ac05_b_one_char_query_caps_items_and_counts_real_matches', () => {
    // Generated data is ASCII, so a single-char subsequence match == substring of lower-cased text.
    const expected = requests.filter(
      (r) => r.name.toLowerCase().includes('e') || r.url.toLowerCase().includes('e'),
    ).length;
    expect(expected).toBeGreaterThan(50);
    const { items, total } = searchPalette('e', requests, []);
    expect(items).toHaveLength(50);
    expect(total).toBe(expected);
  });
});
