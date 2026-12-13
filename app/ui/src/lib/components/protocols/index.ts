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

/** Loads an editor once; afterwards returns it directly, so `{#await}` shows it at once, with no empty frame. */
function loader(load: () => Promise<{ default: ProtocolEditor }>): () => ProtocolEditor | Promise<ProtocolEditor> {
  let editor: ProtocolEditor | undefined;
  return () => editor ?? load().then((m) => (editor = m.default));
}

export const loadGraphqlEditor = loader(() => import('./GraphqlEditor.svelte'));

export const loadRealtimeEditor = loader(() => import('./RealtimeEditor.svelte'));
