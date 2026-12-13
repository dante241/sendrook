// The live session store: it listens on `session://<tab>` before `session_open`, folds the session's
// events (open, message, reconnecting, closed) into `sessions[tab]`, and maps disconnect / send /
// clear onto their commands.
//
// Clause → test:
//   AC-23.a listen before session_open   ac23_a_*
//   AC-23.b open, rows and count         ac23_b_*
//   AC-23.c disconnect and closed        ac23_c_*
//   AC-23.d send and a refused send      ac23_d_*
//   AC-23.h reconnecting, busy           ac23_h_*
//   AC-24.e clear                        ac24_e_*

import { get } from "svelte/store";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  calls,
  emitEvent,
  listenerTargets,
  mockCommands,
} from "../../test/ipc-mock";
import {
  LOG_MAX_MESSAGES,
  clearLog,
  connect,
  disconnect,
  send,
  sessions,
} from "./session";

type Json = any;

const REQ = "01HXSESSTORE0000000000R001";
let seq = 0;
/** A fresh tab id per test: the store is module state. */
const newTab = () => `tab-session-${++seq}`;

const arg = (a: Json, snake: string) =>
  a?.[snake] ??
  a?.[snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase())];

function handshake(subprotocol: string | null): Json {
  return {
    sent: {
      method: "GET",
      url: "wss://chat.example/ws/chat?room=ops",
      version: "HTTP/1.1",
      headers: [],
      body_size: 0,
    },
    status: 101,
    reason: "Switching Protocols",
    headers: [],
    timing: {
      dns: 1000,
      connect: 2000,
      tls: 3000,
      ttfb: 4000,
      download: 0,
      total: 10000,
    },
    tls: null,
    subprotocol,
    warnings: [],
  };
}

function message(
  n: number,
  dir: "sent" | "received" | "info",
  preview: string,
  kind = dir === "info" ? "open" : "text",
): Json {
  return {
    seq: n,
    dir,
    at_unix_us: new Date(2026, 11, 13, 23, 11, 2, 114).getTime() * 1000 + n,
    kind,
    preview,
    size: preview.length,
    sse_event: null,
    sse_id: null,
  };
}

const emit = (tab: string, event: Json) => emitEvent(`session://${tab}`, event);
const emitMessage = (tab: string, m: Json) =>
  emit(tab, { type: "message", ...m });
const session = (tab: string) => get(sessions)[tab];

/** Heard listener counts on `session://<tab>` at each `session_open`. */
let heardAtOpen: number[];
let failOpen: Json = null;
let failSend: Json = null;

beforeEach(() => {
  heardAtOpen = [];
  failOpen = null;
  failSend = null;
  mockCommands({
    session_open: (a: Json) => {
      heardAtOpen.push(listenerTargets(`session://${arg(a, "tab_id")}`).length);
      if (failOpen) throw failOpen;
      return null;
    },
    session_close: () => null,
    session_send: () => {
      if (failSend) throw failSend;
      return null;
    },
    session_clear: () => null,
  });
});

/**
 * The error code a refused command surfaced: the code it rejected with, else one kept in the tab's
 * session state (either way of reporting is allowed).
 */
async function failureCode(
  run: () => Promise<unknown>,
  tab: string,
): Promise<string | null> {
  try {
    await run();
  } catch (e) {
    const code = (e as Json)?.code;
    if (typeof code === "string") return code;
  }
  const kept = JSON.stringify(session(tab) ?? {}).match(
    /"code":"([a-z_]+\.[a-z_]+)"/,
  );
  return kept ? kept[1] : null;
}

/** Connects `tab` and delivers its `open` event with subprotocol `chat.v2`. */
async function opened(tab: string) {
  await connect(tab, REQ);
  await emit(tab, { type: "open", handshake: handshake("chat.v2") });
  await emitMessage(tab, message(1, "info", "chat.v2"));
}

describe("connect", () => {
  it("ac23_a_listens_on_the_session_channel_before_session_open", async () => {
    const tab = newTab();
    await connect(tab, REQ);
    expect(calls("session_open")).toHaveLength(1);
    const open = calls("session_open")[0] as Json;
    expect(arg(open, "tab_id")).toBe(tab);
    expect(arg(open, "id")).toBe(REQ);
    expect(heardAtOpen).toHaveLength(1);
    expect(heardAtOpen[0]).toBeGreaterThan(0);
  });

  it("ac23_h_session_open_refused_busy_reports_the_code_and_leaves_no_session_in_progress", async () => {
    const tab = newTab();
    failOpen = { code: "session.busy", message: "busy", detail: {} };
    expect(await failureCode(() => connect(tab, REQ), tab)).toBe(
      "session.busy",
    );
    expect(["live", "connecting"]).not.toContain(session(tab)?.state);
  });
});

describe("events", () => {
  it("ac23_b_open_makes_the_session_live_with_its_subprotocol_and_start", async () => {
    const tab = newTab();
    await opened(tab);
    const s = session(tab);
    expect(s.state).toBe("live");
    expect(s.subprotocol).toBe("chat.v2");
    expect(typeof s.openedAt).toBe("number");
  });

  it("ac23_b_messages_append_rows_in_order_and_raise_the_count", async () => {
    const tab = newTab();
    await opened(tab);
    const before = session(tab).count;
    await emitMessage(tab, message(2, "sent", '{"type":"join","room":"ops"}'));
    await emitMessage(
      tab,
      message(3, "received", '{"type":"history","count":20}'),
    );
    const s = session(tab);
    expect(s.rows.map((r) => r.seq)).toEqual([1, 2, 3]);
    expect(s.rows[1]).toEqual(
      expect.objectContaining({
        dir: "sent",
        preview: '{"type":"join","room":"ops"}',
      }),
    );
    expect(s.rows[2]).toEqual(
      expect.objectContaining({
        dir: "received",
        preview: '{"type":"history","count":20}',
      }),
    );
    expect(s.count).toBe(before + 2);
  });

  it("ac23_b_events_of_another_tab_do_not_reach_this_session", async () => {
    const tab = newTab();
    const other = newTab();
    await opened(tab);
    await emitMessage(other, message(9, "received", "elsewhere"));
    expect(session(tab).rows.map((r) => r.seq)).toEqual([1]);
  });

  it("ac23_h_reconnecting_puts_the_session_back_to_connecting", async () => {
    const tab = newTab();
    await opened(tab);
    await emit(tab, { type: "reconnecting", attempt: 1, delay_ms: 1000 });
    expect(session(tab).state).toBe("connecting");
  });

  it("ac23_c_closed_ends_the_session", async () => {
    const tab = newTab();
    await opened(tab);
    await emitMessage(tab, message(2, "info", "", "close"));
    await emit(tab, {
      type: "closed",
      code: 4000,
      reason: "bye",
      by: { kind: "server" },
    });
    expect(session(tab).state).toBe("closed");
  });
});

describe("commands", () => {
  it("ac23_c_disconnect_calls_session_close_for_the_tab", async () => {
    const tab = newTab();
    await opened(tab);
    await disconnect(tab);
    expect(calls("session_close")).toHaveLength(1);
    expect(arg(calls("session_close")[0], "tab_id")).toBe(tab);
  });

  it("ac23_d_send_calls_session_send_with_the_message", async () => {
    const tab = newTab();
    await opened(tab);
    const text = '{"type":"msg","text":"ok, rollout 20%"}';
    await send(tab, { format: "json", text });
    expect(calls("session_send")).toHaveLength(1);
    const call = calls("session_send")[0] as Json;
    expect(arg(call, "tab_id")).toBe(tab);
    expect(call.message).toEqual({ format: "json", text });
  });

  it("ac23_d_a_refused_send_reports_its_code_and_adds_no_row", async () => {
    const tab = newTab();
    await opened(tab);
    const rows = session(tab).rows.length;
    failSend = {
      code: "ws.json_invalid",
      message: "bad json",
      detail: { line: "1", column: "9" },
    };
    expect(
      await failureCode(
        () => send(tab, { format: "json", text: '{"type":' }),
        tab,
      ),
    ).toBe("ws.json_invalid");
    expect(session(tab).rows).toHaveLength(rows);
  });

  it("ac24_e_clear_log_calls_session_clear_once_and_empties_the_rows", async () => {
    const tab = newTab();
    await opened(tab);
    await emitMessage(tab, message(2, "received", "x"));
    await clearLog(tab);
    expect(calls("session_clear")).toHaveLength(1);
    expect(arg(calls("session_clear")[0], "tab_id")).toBe(tab);
    expect(session(tab).rows).toEqual([]);
  });
});

describe("log bound", () => {
  it("keeps only the engine's newest messages, dropping the oldest", async () => {
    const tab = newTab();
    await opened(tab);
    for (let n = 2; n <= LOG_MAX_MESSAGES + 2; n++)
      await emitMessage(tab, message(n, "received", `m${n}`));
    const rows = session(tab).rows;
    expect(rows).toHaveLength(LOG_MAX_MESSAGES);
    expect(rows[0].seq).toBe(3);
    expect(rows.at(-1)?.seq).toBe(LOG_MAX_MESSAGES + 2);
  });
});

describe("cancelled handshake", () => {
  it("a handshake cancelled by Disconnect resolves without an error and leaves the tab idle or closed", async () => {
    const tab = newTab();
    let refuse!: (e: Json) => void;
    mockCommands({
      session_open: () => new Promise((_, reject) => (refuse = reject)),
      session_close: () => {
        refuse({ code: "http.cancelled", message: "cancelled", detail: {} });
        return null;
      },
    });
    const opening = connect(tab, REQ);
    await vi.waitFor(() => expect(calls("session_open")).toHaveLength(1));
    expect(session(tab).state).toBe("connecting");
    await disconnect(tab);
    await expect(opening).resolves.toBeUndefined();
    expect(["idle", "closed"]).toContain(session(tab).state);
  });
});
