// Helpers of the GraphQL subscription / Socket.IO acceptance files: the "Fixture GUI" as a mocked IPC
// world over the M7A one (sidebar `Protocols` → GQL Countries, WS Chat stream, SSE Live prices, then
// `SIO Notifications`), the Socket.IO log rows of `realtime-sio` and the 3 `next` rows of
// `graphql-subscribe`, `session://<tab>` events, and lookups by `data-testid`, role and Fluent text only.
// `request_edit` applies `Kind`, `Socketio`, `GraphqlWs`, `Body` and the other field edits to the
// mocked requests.

import { fireEvent, waitFor } from "@testing-library/svelte";
import { expect } from "vitest";
import {
  bootWorkspace,
  calls,
  envSnapshot,
  environment,
  userSettings,
  variable,
  type World,
} from "../harness";
import {
  COUNTRIES_QUERY,
  P,
  VARIABLES,
  arg,
  callCount,
  emitAll,
  find,
  graphqlBody,
  handshake,
  lastCall,
  openRequest,
  protoRequests,
  protoTree,
  protoWorld,
  request,
  type Json,
} from "../m7a/helpers";

export { P, type Json };

// ---------------------------------------------------------------- ids

export const S = {
  sio: "01HXACCEPTM8A0000000SIONTF",
  env: "01HXACCEPTM8A0000000LOCENV",
} as const;

// ---------------------------------------------------------------- fixture GUI

export const SIO_URL = "https://{{sioHost}}/admin";
export const SIO_AUTH = '{ "token": "{{apiKey}}" }';
export const JOIN_OPS = {
  name: "Join ops",
  event: "join",
  args: '["ops"]',
  ack: true,
};

export function sioRequest(socketio: Json = {}): Json {
  return request(S.sio, "SIO Notifications", "GET", SIO_URL, {
    kind: "socketio",
    socketio: {
      auth: SIO_AUTH,
      listeners: ["notify", "presence"],
      messages: [JOIN_OPS],
      ...socketio,
    },
  });
}

/** The M7A requests, `Countries` on `subscription OnPrice`, then `SIO Notifications`. */
export function dialectRequests(
  operation: string | null = "OnPrice",
): Record<string, Json> {
  const requests = protoRequests();
  requests[P.countries] = {
    ...requests[P.countries],
    body: graphqlBody(COUNTRIES_QUERY, VARIABLES, operation),
  };
  requests[S.sio] = sioRequest();
  return requests;
}

const FIELD: Record<string, string> = {
  Kind: "kind",
  Socketio: "socketio",
  GraphqlWs: "graphql_ws",
  Realtime: "realtime",
  Url: "url",
  Headers: "headers",
  Method: "method",
  Name: "name",
  Body: "body",
  Auth: "auth",
  Settings: "settings",
  Description: "description",
  Params: "params",
  PathParams: "path_params",
  DisabledAutoHeaders: "disabled_auto_headers",
};

/** The Fixture GUI world with `session_emit` answered and the dialect edits applied. */
export function dialectWorld(
  patch: Partial<World> = {},
  requests: Record<string, Json> = dialectRequests(),
): Partial<World> {
  const edited = new Set<string>();
  const draft = (id: string) => ({
    request: requests[id],
    dirty: edited.has(id),
    conflict: null,
  });
  return protoWorld(
    {
      envSnapshot: envSnapshot({
        environments: [
          environment(S.env, "Local", [
            variable("countriesApi", "http://127.0.0.1:4000"),
            variable("chatHost", "127.0.0.1:7000"),
            variable("sseHost", "127.0.0.1:7100"),
            variable("sioHost", "127.0.0.1:7200"),
            variable("apiKey", "k-plain"),
            variable("continent", "AS"),
          ]),
        ],
        active: S.env,
        revision: 1,
      }),
      settings: userSettings({ onboarding_seen: true }),
      ...patch,
      handlers: {
        item_create: (a: Json) => {
          const kind = arg(a, "request_kind") ?? "http";
          const extra: Json = { kind };
          if (kind === "socketio") extra.socketio = {};
          requests[P.created] = request(
            P.created,
            a.name,
            kind === "graphql" ? "POST" : "GET",
            "",
            extra,
          );
          return [P.created, protoTree(requests)];
        },
        request_get: (a: Json) => draft(a.id),
        request_edit: (a: Json) => {
          const [kind, value] = Object.entries(a.edit)[0] as [string, Json];
          const next = { ...requests[a.id] };
          const field = FIELD[kind];
          if (field) next[field] = value;
          if (kind === "Kind" && value === "socketio" && !next.socketio)
            next.socketio = {};
          requests[a.id] = next;
          edited.add(a.id);
          return draft(a.id);
        },
        session_emit: () => null,
        ...(patch.handlers ?? {}),
      },
    },
    requests,
  );
}

export async function bootDialects(
  patch: Partial<World> = {},
  requests?: Record<string, Json>,
) {
  const booted = await bootWorkspace(dialectWorld(patch, requests));
  recordOrder();
  return booted;
}

// ---------------------------------------------------------------- IPC order

/** Commands and `listen` registrations in call order since `recordOrder` (`listen:<event>` for the latter). */
export const order: string[] = [];

function recordOrder() {
  order.length = 0;
  const internals = (window as Json).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = (cmd: string, args: Json, ...rest: unknown[]) => {
    if (cmd === "plugin:event|listen") order.push(`listen:${args?.event}`);
    else if (!cmd.startsWith("plugin:")) order.push(cmd);
    return invoke(cmd, args, ...rest);
  };
}

/** `request_edit` calls carrying an edit of `kind` (`Kind`, `Socketio`, `GraphqlWs`, …), in order. */
export function editsOf(kind: string): Json[] {
  return (calls("request_edit" as never) as Json[])
    .filter((c) => c.edit && kind in c.edit)
    .map((c) => c.edit[kind]);
}

// ---------------------------------------------------------------- session log

/** `at_unix_us` of `hh:mm:ss` on 2026-12-14, local time. */
export const atUs = (hh: number, mm: number, ss: number): number =>
  new Date(2026, 11, 14, hh, mm, ss).getTime() * 1000;

/** A `message` event of a dialect session (`SessionMessage` with `event` / `ack_id` / `op_id`). */
export function dialectMessage(
  seq: number,
  dir: "sent" | "received" | "info",
  kind: string,
  preview: string,
  extra: { event?: string; ack_id?: number; op_id?: string } = {},
): Json {
  return {
    type: "message",
    seq,
    dir,
    at_unix_us: atUs(10, 0, seq),
    kind,
    preview,
    size: preview.length,
    sse_event: null,
    sse_id: null,
    ...extra,
  };
}

export const NOTIFY_ARGS = '[{"room":"ops","n":1}]';

/** The 4 rows of the `realtime-sio` log, in order. */
export function sioRows(): Json[] {
  return [
    dialectMessage(1, "info", "open", "s-1", { event: "/admin" }),
    dialectMessage(2, "sent", "event", '["ops"]', { event: "join", ack_id: 1 }),
    dialectMessage(3, "received", "ack", '["ok","ops"]', { ack_id: 1 }),
    dialectMessage(4, "received", "event", NOTIFY_ARGS, { event: "notify" }),
  ];
}

export const nextPreview = (i: number): string =>
  JSON.stringify({ data: { price: { value: 100 + i, at: `t${i}` } } });

/** The 3 `next` rows of `graphql-subscribe`, in order. */
export function nextRows(): Json[] {
  return [1, 2, 3].map((i) =>
    dialectMessage(i, "received", "data", nextPreview(i), {
      event: "next",
      op_id: "1",
    }),
  );
}

export function openEvent(): Json {
  return { type: "open", handshake: handshake(null) };
}

// ---------------------------------------------------------------- flows

/** Opens `SIO Notifications` and clicks `realtime-connect`; returns the tab `session_open` got. */
export async function connectSio(): Promise<string> {
  await openRequest(S.sio, true);
  const before = callCount("session_open");
  await fireEvent.click(await find("realtime-connect"));
  await waitFor(() => expect(callCount("session_open")).toBe(before + 1));
  return arg(lastCall("session_open"), "tab_id") as string;
}

/** `SIO Notifications` connected, `open` received and `rows` logged; returns its tab. */
export async function sioLive(rows: Json[] = sioRows()): Promise<string> {
  const tab = await connectSio();
  await emitAll(tab, [openEvent(), ...rows]);
  return tab;
}

/** Opens `Countries` and clicks `graphql-run` (Subscribe); returns the tab `session_open` got. */
export async function subscribe(): Promise<string> {
  await openRequest(P.countries, true);
  const before = callCount("session_open");
  await fireEvent.click(await find("graphql-run"));
  await waitFor(() => expect(callCount("session_open")).toBe(before + 1));
  return arg(lastCall("session_open"), "tab_id") as string;
}

// ---------------------------------------------------------------- DOM

/** The input / textarea / select of a field (`el` itself or the one inside). */
export function inputIn(el: HTMLElement): HTMLInputElement {
  const i = (
    el.matches("input, textarea, select")
      ? el
      : el.querySelector("input, textarea, select")
  ) as HTMLInputElement | null;
  if (!i) throw new Error(`${el.dataset.testid} has no input`);
  return i;
}

/** The `role="switch"` of a toggle (`el` itself or the one inside). */
export function switchIn(el: HTMLElement): HTMLElement {
  const s =
    el.getAttribute("role") === "switch"
      ? el
      : el.querySelector<HTMLElement>('[role="switch"]');
  if (!s) throw new Error(`${el.dataset.testid} has no role="switch"`);
  return s;
}

export function switchOn(el: HTMLElement): boolean {
  const s = switchIn(el);
  return (
    s.getAttribute("aria-checked") === "true" ||
    (s instanceof HTMLInputElement && s.checked)
  );
}

/** Clicks the switch of `el` until it is `on`. */
export async function setSwitch(el: HTMLElement, on: boolean): Promise<void> {
  if (switchOn(el) !== on) await fireEvent.click(switchIn(el));
  await waitFor(() => expect(switchOn(el)).toBe(on));
}
