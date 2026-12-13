// Static i18n and style guards of the GraphQL / realtime strings: every new code listed and translated,
// every `protocols.ftl` key of the contract in en and vi with parity and no em dash, the hard-coded-style
// guard covering `components/protocols`, and the contrast test pairing the new badge tokens with
// `--sel-bg`.
//
// | Clause  | Tests |
// | AC-25.a | ac25_a_* |
// | AC-25.b | ac25_b_* |
// | AC-25.c | ac25_c_* (the guard's own run is `pnpm -C app/ui test`) |
// | AC-25.f | ac25_f_* (the ratio itself is checked by `contrast.test.ts`) |

import { describe, expect, it } from 'vitest';
import { setLang, t } from '../../../src/lib/i18n';
import { mustRead, repoFiles } from '../m4r/helpers';

const ERRORS = [
  'graphql.variables_invalid',
  'graphql.introspection_failed',
  'graphql.schema_too_large',
  'ws.handshake_failed',
  'ws.accept_invalid',
  'ws.subprotocol_invalid',
  'ws.json_invalid',
  'ws.binary_invalid',
  'ws.message_too_large',
  'sse.event_too_large',
  'sse.bad_response',
  'session.busy',
  'session.not_open',
  'session.receive_only',
  'session.close_code_invalid',
  'session.message_not_found',
  'send.kind_unsupported',
  'export.kind_unsupported',
  'http.cancelled',
];
const WARNINGS = ['session.post_skipped', 'run.kind_skipped', 'export.kind_skipped'];

const PROTOCOLS_KEYS = [
  'request-kind-http',
  'request-kind-graphql',
  'request-kind-websocket',
  'request-kind-sse',
  'graphql-tab-query',
  'graphql-tab-variables',
  'graphql-tab-docs',
  'graphql-run',
  'graphql-operation-label',
  'graphql-completions-label',
  'graphql-subscription-hint',
  'graphql-docs-load',
  'graphql-docs-refetch',
  'graphql-docs-caption',
  'graphql-docs-source',
  'graphql-docs-search',
  'graphql-docs-empty',
  'graphql-docs-no-results',
  'realtime-kind-websocket',
  'realtime-kind-sse',
  'realtime-kind-mqtt',
  'realtime-kind-socketio',
  'realtime-status-live',
  'realtime-status-connecting',
  'realtime-status-closed',
  'realtime-connect',
  'realtime-disconnect',
  'realtime-summary',
  'realtime-config-toggle',
  'realtime-log-label',
  'realtime-log-filter',
  'realtime-log-all',
  'realtime-log-sent',
  'realtime-log-received',
  'realtime-log-clear',
  'realtime-log-col-time',
  'realtime-log-col-message',
  'realtime-log-col-size',
  'realtime-log-open',
  'realtime-log-closed',
  'realtime-log-reconnect',
  'realtime-composer-text',
  'realtime-composer-json',
  'realtime-composer-binary',
  'realtime-composer-saved',
  'realtime-composer-save',
  'realtime-composer-send',
  'realtime-detail-title',
  'realtime-connection-title',
  'realtime-connection-subprotocol',
  'realtime-connection-auth',
  'realtime-connection-auth-source',
  'realtime-connection-auth-owner-request',
  'realtime-connection-auth-owner-folder',
  'realtime-connection-auth-owner-collection',
  'realtime-connection-ping',
  'realtime-connection-ping-unit',
  'realtime-connection-reconnect',
];

/** Message ids (top-level `key =` lines) of a Fluent file. */
function keys(ftl: string): string[] {
  return ftl
    .split('\n')
    .map((l) => /^([a-z][a-z0-9_-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => Boolean(k));
}

const key = (code: string) => code.replaceAll('.', '-');

describe('AC-25 i18n of the new codes and strings', () => {
  it('ac25_a_every_new_code_is_listed_and_translated_in_en_and_vi', () => {
    const listed = mustRead('crates/engine/src/error.rs');
    for (const code of [...ERRORS, ...WARNINGS]) expect(listed, code).toContain(`"${code}"`);
    for (const lang of ['en', 'vi']) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of [...ERRORS, ...WARNINGS]) expect(have.has(key(code)), `${lang} errors.ftl lacks ${key(code)}`).toBe(true);
    }
  });

  it('ac25_b_protocols_ftl_has_every_contract_key_with_parity_and_no_em_dash', () => {
    const en = mustRead('locales/en/protocols.ftl');
    const vi = mustRead('locales/vi/protocols.ftl');
    for (const k of PROTOCOLS_KEYS) {
      expect(keys(en), `en ${k}`).toContain(k);
      expect(keys(vi), `vi ${k}`).toContain(k);
    }
    expect([...keys(vi)].sort()).toEqual([...keys(en)].sort());
    expect(en).not.toContain('—');
    expect(vi).not.toContain('—');
    const palette = { en: keys(mustRead('locales/en/palette.ftl')), vi: keys(mustRead('locales/vi/palette.ftl')) };
    for (const k of ['graphql', 'websocket', 'sse']) {
      expect(palette.en).toContain(`palette-cmd-new-request-${k}`);
      expect(palette.vi).toContain(`palette-cmd-new-request-${k}`);
    }
  });

  it('ac25_c_hard_coded_style_guard_has_a_protocols_block', () => {
    const guard = mustRead('app/ui/src/lib/styles/no-hardcoded-style.test.ts');
    const named = /describe\([^)]*components\/protocols/.test(guard);
    // Or one `describe` per directory under `src/lib/components/` holding Svelte files, found on disk.
    const perTree = /describe\(`source tree \$\{tree\}`/.test(guard) && guard.includes('/src/lib/components/');
    expect(named || perTree, 'a describe block covers components/protocols').toBe(true);
    expect(repoFiles('app/ui/src/lib/components/protocols').some((p) => p.endsWith('.svelte'))).toBe(true);
  });

  it('message and type counts take the plural form of their number', () => {
    setLang('en');
    expect(t('realtime-summary', { duration: '0:12', count: 1 })).toBe('Connected 0:12 · 1 message');
    expect(t('realtime-summary', { duration: '0:12', count: 38 })).toBe('Connected 0:12 · 38 messages');
    expect(t('graphql-docs-source', { types: 1 })).toBe('From introspection · 1 type');
    expect(t('graphql-docs-source', { types: 42 })).toBe('From introspection · 42 types');
    expect(t('graphql-docs-caption', { time: '10:02', types: 1 })).toBe('Schema loaded 10:02 · 1 type');
  });

  it('ac25_f_contrast_test_pairs_the_badge_tokens_with_the_selection_background', () => {
    const contrast = mustRead('app/ui/src/lib/styles/contrast.test.ts');
    for (const token of ['--m-gql', '--m-stream']) expect(contrast, token).toContain(token);
    expect(contrast).toContain('--sel-bg');
  });
});
