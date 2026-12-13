// The GraphQL schema store: `loadSchema(id, refresh)` asks the engine (`graphql_schema`) and keeps the
// result of each request in `schemas` by request id, the info on success and the error on failure.
//
// Clause → test:
//   AC-22.b Load / Refetch arguments   ac22_b_*
//   AC-22.h a failed load              ac22_h_*

import { get } from 'svelte/store';
import { describe, expect, it } from 'vitest';
import { calls, mockCommands } from '../../test/ipc-mock';
import type { GraphqlSchemaInfo } from '../bindings';
import { loadSchema, schemas } from './graphql-schema';

type Json = any;

const id = (s: string) => `01HXGQLST${s}`.padEnd(26, '0');

const INFO: GraphqlSchemaInfo = {
  fetched_unix_ms: new Date(2026, 11, 13, 23, 1).getTime(),
  type_count: 18,
  schema_json: '{"queryType":{"name":"Query"},"types":[]}',
} as GraphqlSchemaInfo;

const FAILED = { code: 'graphql.introspection_failed', message: 'introspection failed', detail: { status: '500', message: 'oops' } };

/** Serves `INFO` for request ids in `ok` and fails introspection for every other id. */
function engine(ok: string[]) {
  mockCommands({
    graphql_schema: (a: Json) => {
      if (ok.includes(a.id)) return INFO;
      throw FAILED;
    },
  });
}

const schemaCalls = () => calls('graphql_schema') as Json[];

describe('loadSchema', () => {
  it('ac22_b_load_asks_graphql_schema_once_without_refresh_and_keeps_the_info', async () => {
    const rid = id('R1');
    engine([rid]);
    expect(schemaCalls()).toEqual([]);
    await expect(loadSchema(rid, false)).resolves.toEqual(INFO);
    expect(schemaCalls()).toEqual([expect.objectContaining({ id: rid, refresh: false })]);
    expect(get(schemas)[rid]).toEqual({ info: INFO });
  });

  it('ac22_b_refetch_asks_graphql_schema_with_refresh', async () => {
    const rid = id('R2');
    engine([rid]);
    await loadSchema(rid, true);
    expect(schemaCalls()).toEqual([expect.objectContaining({ id: rid, refresh: true })]);
    expect(get(schemas)[rid]).toEqual({ info: INFO });
  });

  it('ac22_h_a_failed_load_throws_the_error_and_keeps_it_by_request_id', async () => {
    const good = id('R3');
    const bad = id('R4');
    engine([good]);
    await loadSchema(good, false);
    await expect(loadSchema(bad, false)).rejects.toEqual(expect.objectContaining({ code: 'graphql.introspection_failed' }));
    expect(get(schemas)[bad]).toEqual({ error: expect.objectContaining({ code: 'graphql.introspection_failed' }) });
    expect(get(schemas)[good]).toEqual({ info: INFO });
  });
});
