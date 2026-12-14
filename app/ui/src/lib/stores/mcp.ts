// MCP sessions by tab: the MCP editor's Connect / Restart / Disconnect, its lists and calls go through
// here. `connect` listens on `session://<tab>` before `session_open`, like `session.ts`, so no event is
// missed: `ready` brings the server's facts and asks its tools, resources and prompts; the JSON-RPC lines
// and stderr fold into the tab's rows; `closed` ends the session.

import { writable } from "svelte/store";
import type {
  McpCall_Deserialize,
  McpCallKind,
  McpCallResult,
  McpEntry,
  McpServerInfo,
  SessionEvent,
  SessionMessage,
} from "../bindings";
import { errorInfo, ipc, listenWindow, type Unlisten } from "../ipc";
import { notify } from "./notify";
import { LOG_MAX_MESSAGES } from "./session";

export type McpState = "idle" | "connecting" | "ready" | "closed";

export interface McpSession {
  state: McpState;
  /** What the server said about itself once ready. */
  server: McpServerInfo | null;
  rows: SessionMessage[];
  /** The entries of each kind the server offers, once listed. */
  lists: Partial<Record<McpCallKind, McpEntry[]>>;
}

const IDLE: McpSession = { state: "idle", server: null, rows: [], lists: {} };

const store = writable<Record<string, McpSession>>({});

function update(tab: string, change: (s: McpSession) => Partial<McpSession>) {
  store.update((all) => {
    const prev = all[tab] ?? IDLE;
    return { ...all, [tab]: { ...prev, ...change(prev) } };
  });
}

/** MCP sessions by tab id. */
export const mcpSessions = { subscribe: store.subscribe };

const listeners = new Map<string, Unlisten>();

function stopListening(tab: string) {
  listeners.get(tab)?.();
  listeners.delete(tab);
}

/** Asks the server's entries of every kind it offers; a failed list is reported and left empty. */
async function lists(tab: string, server: McpServerInfo): Promise<void> {
  const kinds = (["tool", "resource", "prompt"] as const).filter(
    (k) => server[`${k}s`],
  );
  await Promise.all(
    kinds.map(async (kind) => {
      try {
        const entries = await ipc.call("mcp_list", { tabId: tab, kind });
        update(tab, (s) => ({ lists: { ...s.lists, [kind]: entries } }));
      } catch (e) {
        notify.error(errorInfo(e));
      }
    }),
  );
}

function onEvent(tab: string, e: SessionEvent) {
  switch (e.type) {
    case "ready":
      update(tab, () => ({ state: "ready", server: e.server }));
      void lists(tab, e.server);
      return;
    case "message": {
      const { type: _, ...m } = e;
      update(tab, (s) => {
        const rows = s.rows.slice(
          Math.max(0, s.rows.length + 1 - LOG_MAX_MESSAGES),
        );
        rows.push(m);
        return { rows };
      });
      return;
    }
    case "closed":
      update(tab, () => ({ state: "closed" }));
      stopListening(tab);
  }
}

/** Opens the MCP session of request `requestId` in tab `tab`; rejects with the engine's error. */
export async function connect(tab: string, requestId: string): Promise<void> {
  stopListening(tab);
  update(tab, () => ({ ...IDLE, state: "connecting" }));
  const stop = await listenWindow<SessionEvent>(`session://${tab}`, (e) =>
    onEvent(tab, e),
  );
  listeners.set(tab, stop);
  try {
    await ipc.call("session_open", {
      tabId: tab,
      id: requestId,
      promptAnswers: {},
      remember: false,
    });
  } catch (e) {
    if (listeners.get(tab) === stop) stopListening(tab);
    update(tab, () => ({ state: "idle" }));
    throw e;
  }
}

/** Closes the session of tab `tab`. */
export async function disconnect(tab: string): Promise<void> {
  await ipc.call("session_close", { tabId: tab });
  stopListening(tab);
  update(tab, () => ({ state: "closed" }));
}

/** Calls a tool, reads a resource or gets a prompt on the ready session of tab `tab`. */
export function call(
  tab: string,
  request: McpCall_Deserialize,
): Promise<McpCallResult> {
  return ipc.call("mcp_call", { tabId: tab, call: request });
}
