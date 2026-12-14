// How an HTTP method is drawn: its colour class (a `--m-*` token) and its badge label. One rule
// everywhere a method is a badge (sidebar rows, request tabs, history, palette, docs): at most five
// monospace characters, so DELETE reads DEL and OPTIONS reads OPT, with the full name in the tooltip.
// The URL bar's native method pop-up, where the verb is chosen, spells each one out. A request of
// another kind (GraphQL, WebSocket, SSE) is drawn by its kind instead of its method.

import type { RequestKind } from '../bindings';

/** The standard methods, in the order the method pop-up lists them. */
export const METHODS = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'] as const;

const KNOWN: Record<string, readonly [cls: string, short: string]> = {
  GET: ['m-get', 'GET'],
  POST: ['m-post', 'POST'],
  PUT: ['m-put', 'PUT'],
  PATCH: ['m-patch', 'PATCH'],
  DELETE: ['m-del', 'DEL'],
  HEAD: ['m-head', 'HEAD'],
  OPTIONS: ['m-options', 'OPT'],
};

/** Colour class and badge label of `method`; any other method is grey and keeps its own name. */
export function methodLook(method: string): { cls: string; short: string } {
  const [cls, short] = KNOWN[method.toUpperCase()] ?? ['m-other', method];
  return { cls, short };
}

const KINDS: Record<Exclude<RequestKind, 'http'>, readonly [cls: string, short: string]> = {
  graphql: ['m-gql', 'GQL'],
  websocket: ['m-stream', 'WS'],
  sse: ['m-stream', 'SSE'],
  grpc: ['m-other', 'GRPC'],
  mcp: ['m-other', 'MCP'],
  socketio: ['m-stream', 'SIO'],
  mqtt: ['m-stream', 'MQTT'],
  soap: ['m-other', 'SOAP'],
};

/** Colour class and badge label of a request of `kind`; an HTTP request looks like its method. */
export function kindLook(kind: RequestKind, method: string): { cls: string; short: string } {
  if (kind === 'http') return methodLook(method);
  const [cls, short] = KINDS[kind];
  return { cls, short };
}
