// `graphql` and `cm6-graphql` stay out of the initial bundle: they load only when a GraphqlEditor mounts,
// and once for two GraphQL tabs. Own file so its module mocks count loads from a fresh module graph.
//
// | Clause  | Tests |
// | AC-21.b | ac21_b_* |

import { waitFor } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import { P, bootProto, find, graphqlBody, openRequest, protoRequests, request } from './helpers';

const loads = vi.hoisted(() => ({ graphql: 0, cm6: 0 }));

vi.mock('graphql', async (importOriginal) => {
  loads.graphql += 1;
  return importOriginal();
});

vi.mock('cm6-graphql', async (importOriginal) => {
  loads.cm6 += 1;
  return importOriginal();
});

describe('AC-21.b lazy GraphQL modules', () => {
  it('ac21_b_graphql_modules_load_once_on_first_graphql_editor_mount', async () => {
    const requests = protoRequests();
    requests[P.extra] = request(P.extra, 'Countries 2', 'POST', '{{countriesApi}}/graphql', { kind: 'graphql', body: graphqlBody() });
    await bootProto({}, requests);
    await openRequest(P.getJson, true);
    await find('request-editor');
    expect(loads).toEqual({ graphql: 0, cm6: 0 });

    await openRequest(P.countries, true);
    await find('graphql-editor');
    await openRequest(P.extra, true);
    await find('graphql-editor');
    await waitFor(() => expect(loads).toEqual({ graphql: 1, cm6: 1 }));
  });
});
