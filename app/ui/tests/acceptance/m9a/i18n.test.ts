// i18n of the API Design strings: every Fluent key of the contract in en and vi, every new code in
// `errors.ftl`, the ten keys whose vi must differ, no em dash in the `apidesign*.ftl` files, and the
// `apidesign` screen in vi: no text node left equal to an en value that vi translates, user data kept.
//
// | Clause  | Tests |
// | AC-31.a | ac31_a_* (`cargo test -p sendrook-i18n` runs in the gate) |
// | AC-31.b | ac31_b_* |
// | AC-31.c | ac31_c_* |
// | AC-31.d | ac31_d_* |
// | AC-31.e | ac31_e_* |

import { waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import { localeSources, placeables } from '../harness';
import { mustRead, repoFiles } from '../m4r/helpers';
import { closeApiDesign, editorReady, find, markers, one, openApiDesign, textNodes, tr } from './helpers';

afterEach(closeApiDesign);

/** Keys of the contract (› UI › Fluent), per file. */
const KEYS: Record<string, string[]> = {
  menu: ['menu-window-api-design'],
  palette: ['palette-cmd-api-design'],
  apidesign: [
    'apidesign-window-title',
    'apidesign-specs',
    'apidesign-spec-new',
    'apidesign-spec-new-title',
    'apidesign-spec-name',
    'apidesign-spec-create',
    'apidesign-spec-rename',
    'apidesign-spec-rename-title',
    'apidesign-spec-delete',
    'apidesign-spec-delete-confirm',
    'apidesign-spec-count',
    'apidesign-empty-title',
    'apidesign-empty-body',
    'apidesign-view-editor',
    'apidesign-view-docs',
    'apidesign-sync',
    'apidesign-sync-stale',
    'apidesign-subtitle',
    'apidesign-subtitle-invalid',
  ],
  'apidesign-editor': [
    'apidesign-editor-label',
    'apidesign-changed-title',
    'apidesign-changed-body',
    'apidesign-changed-reload',
    'apidesign-changed-keep',
    'apidesign-deleted-title',
    'apidesign-deleted-save',
    'apidesign-deleted-close',
    'apidesign-save-failed',
  ],
  'apidesign-problems': [
    'apidesign-problems',
    'apidesign-problems-all',
    'apidesign-problems-errors',
    'apidesign-problem-location',
    'apidesign-problem-error',
    'apidesign-problem-warning',
    'apidesign-problem-hint',
    'apidesign-problems-none',
  ],
  'apidesign-docs': [
    'apidesign-docs-servers',
    'apidesign-docs-parameters',
    'apidesign-docs-param-name',
    'apidesign-docs-param-in',
    'apidesign-docs-param-type',
    'apidesign-docs-param-required',
    'apidesign-docs-request-body',
    'apidesign-docs-responses',
    'apidesign-docs-deprecated',
    'apidesign-docs-show',
    'apidesign-docs-untagged',
    'apidesign-docs-unavailable',
  ],
  'apidesign-sync': [
    'apidesign-sync-title',
    'apidesign-sync-target',
    'apidesign-sync-target-new',
    'apidesign-sync-added',
    'apidesign-sync-updated',
    'apidesign-sync-conflicts',
    'apidesign-sync-moved',
    'apidesign-sync-orphaned',
    'apidesign-sync-keep-mine',
    'apidesign-sync-use-spec',
    ...['name', 'url', 'params', 'headers', 'body', 'auth', 'description', 'base_url'].map((g) => `apidesign-sync-group-${g}`),
    'apidesign-sync-apply',
    'apidesign-sync-cancel',
    'apidesign-sync-nothing',
    'apidesign-sync-relink',
    'apidesign-sync-done',
  ],
};

/** The codes of the contract (› Mã). */
const CODES = [
  'spec.not_found',
  'spec.path_invalid',
  'spec.exists',
  'spec.changed_on_disk',
  'spec.too_large',
  'spec.not_utf8',
  'spec.syntax',
  'spec.not_openapi',
  'spec.version_unsupported',
  'spec.sync_expired',
  'spec.sync_unknown_item',
  'spec.nothing_selected',
  'spec.schema_required',
  'spec.schema_unknown_field',
  'spec.schema_type',
  'spec.schema_enum',
  'spec.schema_empty',
  'spec.schema_pattern',
  'spec.schema_format',
  'spec.schema_invalid',
  'spec.operation_no_responses',
  'spec.ref_missing',
  'spec.ref_cycle',
  'spec.ref_external',
  'spec.component_unused',
  'spec.info_no_description',
  'spec.no_servers',
  'spec.operation_id_duplicate',
  'spec.operation_id_missing',
  'spec.operation_no_success',
  'spec.path_ambiguous',
  'spec.path_param_empty',
  'spec.path_param_not_required',
  'spec.path_param_undeclared',
  'spec.path_param_unused',
  'spec.path_trailing_slash',
  'spec.response_no_description',
  'spec.summary_lowercase',
  'spec.tag_undefined',
  'spec.sync_duplicate_link',
  'spec.sync_undo_stale',
];

/** The keys whose vi must differ from en (AC-31). */
const TRANSLATED = [
  'apidesign-specs',
  'apidesign-view-docs',
  'apidesign-sync',
  'apidesign-problems',
  'apidesign-problems-errors',
  'apidesign-changed-reload',
  'apidesign-sync-title',
  'spec-operation_no_responses',
  'spec-summary_lowercase',
  'spec-response_no_description',
];

/** Message ids of a Fluent text (attributes and continuation lines skipped). */
function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-zA-Z][\w-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => !!k);
}

describe('AC-31 Fluent keys and codes', () => {
  it('ac31_a_every_contract_key_is_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      for (const [file, want] of Object.entries(KEYS)) {
        const have = new Set(keys(mustRead(`locales/${lang}/${file}.ftl`)));
        for (const k of want) expect(have.has(k), `${lang}/${file}.ftl lacks ${k}`).toBe(true);
      }
    }
  });

  it('ac31_b_every_new_code_has_an_errors_ftl_key_in_en_and_vi', () => {
    for (const lang of ['en', 'vi']) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of CODES) expect(have.has(code.replaceAll('.', '-')), `${lang}/errors.ftl lacks ${code}`).toBe(true);
    }
  });

  it('ac31_c_the_ten_listed_keys_differ_in_vi', () => {
    for (const id of TRANSLATED) expect(tr('vi', id, { count: 1 }), id).not.toBe(tr('en', id, { count: 1 }));
  });

  it('ac31_d_no_em_dash_in_the_apidesign_ftl_files', () => {
    const files = repoFiles('locales').filter((p) => /^(en|vi)\/apidesign[\w-]*\.ftl$/.test(p));
    expect(files.length).toBeGreaterThanOrEqual(10);
    for (const f of files) expect(mustRead(`locales/${f}`).includes('—'), f).toBe(false);
  });
});

describe('AC-31.e the apidesign screen in vi', () => {
  it('ac31_e_no_text_node_is_left_in_english_and_user_data_is_kept', async () => {
    await openApiDesign({ lang: 'vi' });
    await editorReady();
    await find('spec-problems');
    await waitFor(() => expect(markers()).toHaveLength(3));
    await waitFor(() => expect(one('apidesign-subtitle')).not.toBeNull());

    const en = new Set<string>();
    for (const [path, src] of Object.entries(localeSources())) {
      if (!/\/locales\/en\/apidesign[\w-]*\.ftl$/.test(path)) continue;
      for (const id of keys(src).filter((k) => k.startsWith('apidesign') && placeables(k).length === 0)) {
        const e = tr('en', id);
        if (e !== tr('vi', id)) en.add(e);
      }
    }
    expect(en.size).toBeGreaterThan(0);
    const nodes = textNodes(one('apidesign-window')!);
    const left = nodes.filter((n) => en.has(n));
    expect(left, 'text nodes still in English').toEqual([]);
    expect(nodes).toContain('users.openapi.yaml');
    expect(nodes).toContain('petstore.yaml');
    expect(nodes.join('\n')).toContain('paths./users.get.summary');
  });
});
