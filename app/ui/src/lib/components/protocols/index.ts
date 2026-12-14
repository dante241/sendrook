// The editors of the non-HTTP request kinds, loaded on first use so an HTTP-only workspace never pays
// for them (the GraphQL one pulls in the GraphQL language support).

import type { Component, Snippet } from 'svelte';
import type { RequestDraft_Serialize } from '../../bindings';

/** Props every request-pane editor takes, like `RequestEditor`. */
export interface ProtocolEditorProps {
  id: string;
  /** The tab showing the request: a live session belongs to it. */
  tabId?: string;
  initial?: RequestDraft_Serialize | null;
  response?: Snippet;
}

export type ProtocolEditor = Component<ProtocolEditorProps>;

/** Loads an editor once; afterwards returns it directly, so `{#await}` shows it at once, with no empty frame. */
function loader(load: () => Promise<{ default: ProtocolEditor }>): () => ProtocolEditor | Promise<ProtocolEditor> {
  let editor: ProtocolEditor | undefined;
  return () => editor ?? load().then((m) => (editor = m.default));
}

export const loadGraphqlEditor = loader(() => import('./GraphqlEditor.svelte'));

export const loadRealtimeEditor = loader(() => import('./RealtimeEditor.svelte'));

export const loadGrpcEditor = loader(() => import('./GrpcEditor.svelte'));

export const loadMcpEditor = loader(() => import('./McpEditor.svelte'));

export const loadSoapEditor = loader(() => import('./SoapEditor.svelte'));

/** The composer of each tab, so Send (Mod+Enter) sends what it holds. */
const composers = new Map<string, () => Promise<void>>();

/** Registers the composer of tab `tab`; returns the unregister. */
export function setComposer(tab: string, sendIt: () => Promise<void>): () => void {
  composers.set(tab, sendIt);
  return () => {
    if (composers.get(tab) === sendIt) composers.delete(tab);
  };
}

/** Sends the composer of tab `tab`, when it has one (an open SSE stream has none). */
export function sendComposer(tab: string): Promise<void> {
  return composers.get(tab)?.() ?? Promise.resolve();
}
