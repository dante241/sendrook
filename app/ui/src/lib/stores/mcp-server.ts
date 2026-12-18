// The local MCP server as this window sees it: its status, the newest activity rows and the permission
// questions asked of this window. Started once per window (the main window at boot, the Settings window
// from its MCP section) and kept for the window's life, so a panel opened later shows what happened while
// it was closed. A question waits while another Sheet or Alert is open and shows once that one closes.

import { get, writable } from 'svelte/store';
import type { McpActivity_Serialize, McpAskClosed, McpAsk_Serialize, McpServerStatus_Serialize } from '../bindings';
import { errorInfo, IpcError, ipc, listenWindow } from '../ipc';
import { modalOpen } from '../ui/modal';
import { notify } from './notify';

export type McpServerStatus = McpServerStatus_Serialize;
export type McpActivity = McpActivity_Serialize;
export type McpAsk = McpAsk_Serialize;

/** Activity rows kept, newest last. */
export const ACTIVITY_LIMIT = 100;
/** How often a waiting question looks again whether the other Sheet or Alert has closed. */
const ASK_RETRY_MS = 100;

/** The server's status; `null` until the first answer or event. */
export const mcpStatus = writable<McpServerStatus | null>(null);
/** The newest `ACTIVITY_LIMIT` tool calls, oldest first. */
export const mcpActivity = writable<McpActivity[]>([]);
/** The question shown now; `null` when none is (or while it waits behind another modal). */
export const mcpAsk = writable<McpAsk | null>(null);

/** Questions from this window's assistant the server still waits on, oldest first (shown or not). */
export const mcpInAppAsks = writable<McpAsk[]>([]);

/** Whether the activity sheet is open (mounted by the window, outside the panel that opens it). */
export const mcpActivityOpen = writable(false);

/** Questions not shown yet, oldest first. */
let waiting: McpAsk[] = [];
let retry: ReturnType<typeof setTimeout> | null = null;
let started = false;
let stops: (() => void)[] = [];
/** Bumped by `resetMcpServerStore` so a start still in flight drops what it set up. */
let generation = 0;

/** Rows by `seq`, newest `ACTIVITY_LIMIT` kept. */
function merge(rows: McpActivity[], more: McpActivity[]): McpActivity[] {
  const bySeq = new Map(rows.map((r) => [r.seq, r]));
  for (const r of more) bySeq.set(r.seq, r);
  return [...bySeq.values()].sort((a, b) => a.seq - b.seq).slice(-ACTIVITY_LIMIT);
}

/** Shows the oldest waiting question when nothing is shown and no other modal is open. */
function pump() {
  if (retry !== null || get(mcpAsk) || waiting.length === 0) return;
  if (modalOpen()) {
    retry = setTimeout(() => {
      retry = null;
      pump();
    }, ASK_RETRY_MS);
    return;
  }
  mcpAsk.set(waiting.shift()!);
}

function asked(ask: McpAsk) {
  if (ask.in_app) mcpInAppAsks.update((asks) => [...asks, ask]);
  waiting.push(ask);
  pump();
}

/** The server stopped waiting for `id` (answered elsewhere, timed out, cancelled): drop it unanswered. */
function closed({ id }: McpAskClosed) {
  waiting = waiting.filter((a) => a.id !== id);
  dropInApp(id);
  if (get(mcpAsk)?.id === id) mcpAsk.set(null);
  pump();
}

function dropInApp(id: string) {
  if (get(mcpInAppAsks).some((a) => a.id === id)) mcpInAppAsks.update((asks) => asks.filter((a) => a.id !== id));
}

/** Answers the shown question; the next waiting one follows. An ask the server already closed is gone. */
export async function answerMcpAsk(allow: boolean): Promise<void> {
  const ask = get(mcpAsk);
  if (!ask) return;
  mcpAsk.set(null);
  dropInApp(ask.id);
  pump();
  try {
    await ipc.call('mcp_server_answer', { id: ask.id, allow });
  } catch (e) {
    if (!(e instanceof IpcError && e.code === 'mcp_server.not_found')) notify.error(errorInfo(e));
  }
}

/** Follows the server's events and reads its status and activity; later calls do nothing. */
export function startMcpServerStore(): void {
  if (started) return;
  started = true;
  const mine = generation;
  const keep = (stop: () => void) => (mine === generation ? stops.push(stop) : stop());
  let statusSeen = false;
  void ipc
    .listen<McpServerStatus>('mcp-server://status', (s) => {
      statusSeen = true;
      mcpStatus.set(s);
    })
    .then(keep);
  void ipc.listen<McpActivity>('mcp-server://activity', (row) => mcpActivity.update((rows) => merge(rows, [row]))).then(keep);
  void listenWindow<McpAsk>('mcp-server://ask', asked).then(keep);
  void listenWindow<McpAskClosed>('mcp-server://ask-closed', closed).then(keep);
  void ipc
    .call('mcp_server_status')
    .then((s) => {
      if (mine === generation && !statusSeen) mcpStatus.set(s);
    })
    .catch((e) => notify.error(errorInfo(e)));
  void ipc
    .call('mcp_server_activity')
    .then((rows) => {
      if (mine === generation) mcpActivity.update((have) => merge(have, rows));
    })
    .catch((e) => notify.error(errorInfo(e)));
}

/** Back to not started (a fresh window), so tests can boot without a previous boot's server state. */
export function resetMcpServerStore(): void {
  generation++;
  for (const stop of stops) stop();
  stops = [];
  started = false;
  waiting = [];
  if (retry !== null) clearTimeout(retry);
  retry = null;
  mcpStatus.set(null);
  mcpActivity.set([]);
  mcpAsk.set(null);
  mcpInAppAsks.set([]);
  mcpActivityOpen.set(false);
}
