// The request kinds a request can be switched to, in one order for the kind picker at the start of every
// request line (`KindPicker`): its list names each kind in full, its face reads the short label (`GQL`,
// as an HTTP request's face reads `GET`; gRPC, MCP, Socket.IO, MQTT and SOAP read their full names,
// M7A AC-20.g, M7B T16).

import type { RequestKind } from '../../bindings';
import { t } from '../../i18n';
import { kindLook } from '../../ui/method';

export const REQUEST_KINDS: readonly RequestKind[] = ['http', 'graphql', 'websocket', 'sse', 'grpc', 'mcp', 'socketio', 'mqtt', 'soap'];

/** Kinds whose kind pop-up reads the short badge label rather than the full name. */
const SHORT_KINDS: readonly RequestKind[] = ['graphql', 'websocket', 'sse'];

/** Each kind with its full name (`request-kind-*`) and the face label of the kind picker. Call it in a
 *  `$derived` so the names follow the language. */
export function requestKindChoices(): { value: RequestKind; label: string; short: string }[] {
  return REQUEST_KINDS.map((k) => {
    const label = t(`request-kind-${k}`);
    return { value: k, label, short: SHORT_KINDS.includes(k) ? kindLook(k, '').short : label };
  });
}
