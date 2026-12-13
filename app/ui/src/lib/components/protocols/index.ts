// The editors of the non-HTTP request kinds, loaded on first use so an HTTP-only workspace never pays
// for them (the GraphQL one pulls in the GraphQL language support).

import type { Component, Snippet } from 'svelte';
import type { RequestDraft_Serialize } from '../../bindings';

/** Props every request-pane editor takes, like `RequestEditor`. */
export interface ProtocolEditorProps {
  id: string;
  initial?: RequestDraft_Serialize | null;
  response?: Snippet;
}

export type ProtocolEditor = Component<ProtocolEditorProps>;

export const loadGraphqlEditor = (): Promise<ProtocolEditor> => import('./GraphqlEditor.svelte').then((m) => m.default);

export const loadRealtimeEditor = (): Promise<ProtocolEditor> => import('./RealtimeEditor.svelte').then((m) => m.default);
