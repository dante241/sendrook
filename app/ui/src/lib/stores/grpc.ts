// The services of gRPC requests, cached by request id: the editor's Services aside and method pop-up
// read them. A load already under way is shared, so a second ask (Load clicked while loading) makes no
// second call; Refetch asks the engine with `refresh`, which also refreshes its descriptor cache.

import { get, writable } from 'svelte/store';
import type { GrpcServices } from '../bindings';
import { ipc } from '../ipc';

const store = writable<Record<string, GrpcServices>>({});
const loading = new Map<string, Promise<GrpcServices>>();

/** Loaded services by request id. */
export const grpcServices = { subscribe: store.subscribe };

/** The services of request `id`: the cached ones unless `refresh`; rejects with the engine's error. */
export function loadServices(id: string, refresh: boolean): Promise<GrpcServices> {
  const pending = loading.get(id);
  if (pending && !refresh) return pending;
  const cached = get(store)[id];
  if (cached && !refresh) return Promise.resolve(cached);
  const load = ipc
    .call('grpc_services', { id, refresh, draft: null })
    .then((services) => {
      store.update((all) => ({ ...all, [id]: services }));
      return services;
    })
    .finally(() => {
      if (loading.get(id) === load) loading.delete(id);
    });
  loading.set(id, load);
  return load;
}

/** Forgets the services of request `id` (its source changed). */
export function forgetServices(id: string): void {
  store.update(({ [id]: _, ...rest }) => rest);
}
