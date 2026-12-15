// i18n of the mock server strings: every Fluent key of the contract in en and vi (and the `cli-mock-*`
// keys), vi translated except the three unit keys, no em dash in the four mock `.ftl` files, and the
// `apidesign` screen in vi: no text node left equal to an en value that vi translates, user data kept,
// the source caption cut with an ellipsis and titled with the full vi sentence.
//
// | Clause  | Tests |
// | AC-31.a | ac31_a_* |
// | AC-31.b | ac31_b_* |
// | AC-31.c | ac31_c_* |
// | AC-31.d | ac31_d_* |
// | AC-31.e | ac31_e_* |

import { waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { localeSources, placeables } from '../harness';
import { mustRead } from '../m4r/helpers';
import { all, closeApiDesign, declsFor, find, one, openMockDesign, text, textNodes, tr } from './helpers';

afterEach(async () => {
  await closeApiDesign();
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1024 });
});

/** Keys of the contract (› UI › Fluent), per file. */
const KEYS: Record<string, string[]> = {
  'apidesign-mock': [
    'apidesign-mock-servers',
    'apidesign-mock-port',
    'apidesign-mock-stopped',
    'apidesign-mock-start',
    'apidesign-mock-stop',
    'apidesign-mock-delete',
    'apidesign-mock-server',
    'apidesign-mock-toggle',
    'apidesign-mock-source',
    'apidesign-mock-latency',
    'apidesign-mock-ms',
    'apidesign-mock-error-rate',
    'apidesign-mock-percent',
    'apidesign-mock-invalid-latency',
    'apidesign-mock-invalid-error-rate',
  ],
  'apidesign-mock-traffic': [
    'apidesign-mock-traffic',
    'apidesign-mock-traffic-last',
    'apidesign-mock-traffic-none',
    'apidesign-mock-hit-example',
    'apidesign-mock-hit-spec-example',
    'apidesign-mock-hit-generated',
    'apidesign-mock-hit-injected',
    'apidesign-mock-hit-no-route',
    'apidesign-mock-hit-method',
    'apidesign-mock-hit-no-response',
    'apidesign-mock-hit-preflight',
  ],
};

/** The keys whose vi may equal en (AC-31.b). */
const SAME = ['apidesign-mock-port', 'apidesign-mock-ms', 'apidesign-mock-percent'];

const ARGS = { name: 'users.openapi.yaml', examples: 6, count: 5, port: 4010 };

/** Message ids of a Fluent text (attributes and continuation lines skipped). */
function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

describe('AC-31 Fluent keys', () => {
  it('ac31_a_every_contract_key_is_in_en_and_vi_and_cli_mock_keys_too', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, want] of Object.entries(KEYS)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of want) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
    const en = keys(mustRead('locales/en/cli.ftl')).filter((k) => k.startsWith('cli-mock-'));
    const vi = new Set(keys(mustRead('locales/vi/cli.ftl')));
    expect(en).toEqual(expect.arrayContaining(['cli-mock-reload', 'cli-mock-reload-failed']));
    for (const k of en) expect(vi.has(k), `vi/cli.ftl lacks ${k}`).toBe(true);
  });

  it('ac31_b_vi_differs_from_en_for_every_mock_key_but_the_three_units', () => {
    const ids = Object.values(KEYS).flat();
    for (const id of ids.filter((k) => !SAME.includes(k))) {
      expect(tr('vi', id, ARGS), id).not.toBe(tr('en', id, ARGS));
    }
  });

  it('ac31_c_no_em_dash_in_the_mock_ftl_files', () => {
    for (const lang of ['en', 'vi']) {
      for (const file of ['apidesign-mock', 'apidesign-mock-traffic', 'cli', 'errors']) {
        expect(mustRead(`locales/${lang}/${file}.ftl`).includes('—'), `${lang}/${file}.ftl`).toBe(false);
      }
    }
  });
});

describe('AC-31 the apidesign screen in vi', () => {
  it('ac31_d_no_mock_text_node_is_left_in_english_and_user_data_is_kept', async () => {
    await openMockDesign({ lang: 'vi' });
    await find('mock-bar');
    await find('mock-servers');
    await waitFor(() => expect(all('mock-hit')).toHaveLength(4));

    const en = new Set<string>();
    for (const [path, src] of Object.entries(localeSources())) {
      if (!/\/locales\/en\/apidesign-mock[\w-]*\.ftl$/.test(path)) continue;
      for (const id of keys(src).filter((k) => k.startsWith('apidesign-mock') && placeables(k).length === 0)) {
        const e = tr('en', id);
        if (e !== tr('vi', id)) en.add(e);
      }
    }
    expect(en.size).toBeGreaterThan(0);
    const nodes = textNodes(one('apidesign-window')!);
    expect(
      nodes.filter((n) => en.has(n)),
      'text nodes still in English',
    ).toEqual([]);
    expect(nodes.join('\n')).toContain('Users mock');
    expect(nodes.join('\n')).toContain('/users?page=1');
    expect(nodes.join('\n')).toContain('http://127.0.0.1:4010');
  });

  it('ac31_e_at_1024_px_the_vi_source_caption_ellipsizes_with_the_full_title', async () => {
    Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1024 });
    window.dispatchEvent(new Event('resize'));
    await openMockDesign({ lang: 'vi' });
    const src = await find('mock-source');
    const full = tr('vi', 'apidesign-mock-source', { examples: 6 });
    await waitFor(() => expect(src.getAttribute('title')).toBe(full));
    expect(text(src)).toBe(full);
    expect(declsFor(src, 'text-overflow')).toContain('ellipsis');
    expect(declsFor(src, 'overflow')).toContain('hidden');
    expect(declsFor(src, 'white-space')).toContain('nowrap');
  });
});
