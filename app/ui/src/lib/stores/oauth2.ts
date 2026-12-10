// OAuth2 token info per auth owner (request, folder or collection id): what the engine reports about
// the token (never the token itself). The engine runs the sign-in; `authorize` only starts it, hands
// the flow to the caller (device code dialog), listens to its `auth://<flow_id>` progress and waits.

import { writable } from 'svelte/store';
import type { OAuth2Flow_Serialize, OAuth2Progress, TokenInfo_Serialize } from '../bindings';
import { errorInfo, ipc, listenWindow } from '../ipc';
import { notify } from './notify';

const store = writable<Record<string, TokenInfo_Serialize | null>>({});
/** Bumped per owner whenever its token changes here, so an older `token_get` answer is dropped. */
const generation = new Map<string, number>();
/** Flows the user cancelled: their failing `wait` is expected, not an error to show. */
const cancelled = new Set<string>();

function setToken(ownerId: string, token: TokenInfo_Serialize | null) {
  store.update((all) => ({ ...all, [ownerId]: token }));
}

function bump(ownerId: string): number {
  const next = (generation.get(ownerId) ?? 0) + 1;
  generation.set(ownerId, next);
  return next;
}

/** The sign-in in progress as the caller sees it: the flow, then its `auth://` status. */
export interface FlowWatcher {
  onflow(flow: OAuth2Flow_Serialize | null): void;
  onprogress?(status: string): void;
}

export const oauth2 = {
  subscribe: store.subscribe,

  /** Reads the stored token info of `ownerId`. */
  async load(ownerId: string): Promise<void> {
    const at = bump(ownerId);
    try {
      const token = await ipc.call('auth_oauth2_token_get', { ownerId });
      if (generation.get(ownerId) === at) setToken(ownerId, token);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },

  /** Starts the sign-in of `ownerId` and waits for its token; a failure is an error card and keeps the old token. */
  async authorize(ownerId: string, watch: FlowWatcher): Promise<void> {
    let stop: (() => void) | null = null;
    let flowId: string | null = null;
    try {
      const flow = await ipc.call('auth_oauth2_authorize', { ownerId });
      flowId = flow.flow_id;
      watch.onflow(flow);
      stop = await listenWindow<OAuth2Progress>(`auth://${flow.flow_id}`, (p) => watch.onprogress?.(p.status));
      const token = await ipc.call('auth_oauth2_wait', { flowId: flow.flow_id });
      bump(ownerId);
      setToken(ownerId, token);
    } catch (e) {
      if (flowId === null || !cancelled.has(flowId)) notify.error(errorInfo(e));
    } finally {
      stop?.();
      if (flowId !== null) cancelled.delete(flowId);
      watch.onflow(null);
    }
  },

  /** Stops sign-in `flowId`; its `wait` then fails without an error card. */
  async cancel(flowId: string): Promise<void> {
    cancelled.add(flowId);
    try {
      await ipc.call('auth_oauth2_cancel', { flowId });
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },

  /** Forgets the token of `ownerId`. */
  async clear(ownerId: string): Promise<void> {
    try {
      await ipc.call('auth_oauth2_token_clear', { ownerId });
      bump(ownerId);
      setToken(ownerId, null);
    } catch (e) {
      notify.error(errorInfo(e));
    }
  },
};
