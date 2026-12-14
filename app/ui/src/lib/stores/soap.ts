// The operations of SOAP requests' WSDLs, cached by request id: the editor's Operations aside reads them.
// A load already under way is shared, so a second ask (Load clicked while loading) makes no second call;
// Refetch asks the engine with `refresh`, which also refreshes its WSDL cache. Also remembers the
// envelope last filled from an operation, so picking another one only asks before replacing an edit.

import { writable } from 'svelte/store';
import type { Request_Serialize, SoapServices } from '../bindings';
import { ipc } from '../ipc';

const store = writable<Record<string, SoapServices>>({});
const loading = new Map<string, Promise<SoapServices>>();
const filled = new Map<string, string>();

/** Loaded operations by request id. */
export const soapServices = { subscribe: store.subscribe };

/** The operations of request `id`, read from the WSDL of `draft` (the request open in the editor);
 *  rejects with the engine's error. */
export function loadOperations(id: string, refresh: boolean, draft: Request_Serialize | null): Promise<SoapServices> {
  const pending = loading.get(id);
  if (pending && !refresh) return pending;
  const load = ipc
    .call('soap_operations', { id, refresh, draft })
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

/** Records `envelope` as the one filled into request `id` from an operation. */
export function rememberEnvelope(id: string, envelope: string): void {
  filled.set(id, envelope);
}

/** The envelope last filled into request `id` from an operation, if any. */
export function filledEnvelope(id: string): string | undefined {
  return filled.get(id);
}
