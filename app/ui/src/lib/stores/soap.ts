// The operations of SOAP requests' WSDLs, cached by request id: the editor's Operations aside reads them.
// A load already under way for the same WSDL is shared, so a second ask (Load clicked while loading) makes
// no second call; a changed WSDL location starts its own load, and only the latest one fills the cache;
// Refetch asks the engine with `refresh`, which also refreshes its WSDL cache. Also remembers the
// envelope last filled from an operation, so picking another one only asks before replacing an edit.

import { writable } from 'svelte/store';
import type { Request_Serialize, SoapServices } from '../bindings';
import { ipc } from '../ipc';

const store = writable<Record<string, SoapServices>>({});
const loading = new Map<string, { wsdl: string | undefined; load: Promise<SoapServices> }>();
const filled = new Map<string, string>();

/** Loaded operations by request id. */
export const soapServices = { subscribe: store.subscribe };

/** The operations of request `id`, read from the WSDL of `draft` (the request open in the editor);
 *  rejects with the engine's error. */
export function loadOperations(id: string, refresh: boolean, draft: Request_Serialize | null): Promise<SoapServices> {
  const wsdl = draft?.soap?.wsdl;
  const pending = loading.get(id);
  if (pending && !refresh && pending.wsdl === wsdl) return pending.load;
  const load: Promise<SoapServices> = ipc
    .call('soap_operations', { id, refresh, draft })
    .then((services) => {
      if (loading.get(id)?.load === load) store.update((all) => ({ ...all, [id]: services }));
      return services;
    })
    .finally(() => {
      if (loading.get(id)?.load === load) loading.delete(id);
    });
  loading.set(id, { wsdl, load });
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
