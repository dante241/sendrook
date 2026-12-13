// The GraphQL schema of each request, as the engine introspected it (`graphql_schema`), or the error of
// the last load. Feeds the query editor's completion and lint and the docs explorer.

import { writable, type Readable } from 'svelte/store';
import type { ErrorInfo, GraphqlSchemaInfo, Id } from '../bindings';
import { errorInfo, ipc } from '../ipc';

export type SchemaEntry = { info: GraphqlSchemaInfo } | { error: ErrorInfo };

const store = writable<Record<Id, SchemaEntry>>({});

export const schemas: Readable<Record<Id, SchemaEntry>> = { subscribe: store.subscribe };

/** Forgets every schema: the engine drops its cache when the workspace changes, and so does the window. */
export function clearSchemas(): void {
  store.set({});
}

/** Loads the schema of request `id` (the engine's cached one unless `refresh`); a failure is kept and thrown. */
export async function loadSchema(id: Id, refresh: boolean): Promise<GraphqlSchemaInfo> {
  try {
    const info = await ipc.call('graphql_schema', { id, refresh });
    store.update((s) => ({ ...s, [id]: { info } }));
    return info;
  } catch (e) {
    const error = errorInfo(e);
    store.update((s) => ({ ...s, [id]: { error } }));
    throw error;
  }
}
