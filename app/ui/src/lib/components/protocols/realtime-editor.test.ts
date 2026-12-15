// The request pane of a WebSocket / SSE request: the kind switch, the status pill, the URL, Connect /
// Disconnect and the summary on the request line; the composer (format, saved messages, Send ⌘↵);
// the Connection card; the folded Headers / Auth / Settings strip; the message log fed by the session
// store from `session://<tab>`.
//
// Clause → test:
//   AC-23.a Connect listens first     ac23_a_*
//   AC-23.b open: Live, summary       ac23_b_*
//   AC-23.c Disconnect, closed        ac23_c_*
//   AC-23.d composer send / error     ac23_d_*
//   AC-23.e saved messages            ac23_e_*
//   AC-23.f SSE                       ac23_f_*
//   AC-23.g ping / reconnect          ac23_g_*
//   AC-23.h reconnecting, busy        ac23_h_*
//   AC-23.i config strip              ac23_i_*
//   AC-24.d follow-tail in the editor ac24_d_*
//   AC-19.f ⌘↵ sends the composer     ac19_f_*
//   AC-20.e kind switch               ac20_e_*
//   AC-25.d Vietnamese                ac25_d_*
//   AC-25.e keyboard and a11y         ac25_e_*
//   AC-27.b long URL title            ac27_b_*

import { EditorView } from "@codemirror/view";
import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { flushSync } from "svelte";
import { get } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  arg,
  bootWorkspace,
  callCount,
  calls,
  emitEvent,
  errorInfo,
  lastCall,
  listenerTargets,
  menus,
  openRequest,
  press,
  request,
  responseView,
  timing,
  tr,
  type Json,
} from "../../../../tests/acceptance/harness";
import { choose, faceLabel, listLabels } from "../../../test/picker";
import { executeCommand } from "../../commands";
import { setLang, t, tCode } from "../../i18n";
import { sessions } from "../../stores/session";
import { tabs } from "../../stores/tabs";

const id = (s: string) => `01HXRTED${s}`.padEnd(26, "0");
const PROTOCOLS = id("C1");
const CHAT = id("R1");
const PRICES = id("R2");
const PINGED = id("R3");
const LONG = id("R4");

const SAVED = [
  { name: "ping", format: "json", text: '{"type":"ping"}' },
  { name: "subscribe", format: "text", text: "subscribe ops" },
];
const LONG_URL = (() => {
  const head = "wss://{{chatHost}}/ws/chat?room=";
  return head + "x".repeat(200 - head.length);
})();

function requests(): Record<string, Json> {
  return {
    [CHAT]: request(
      CHAT,
      "Chat stream",
      "GET",
      "wss://{{chatHost}}/ws/chat?room=ops",
      { kind: "websocket", realtime: { messages: SAVED } },
    ),
    [PRICES]: request(
      PRICES,
      "Live prices",
      "GET",
      "http://{{sseHost}}/sse/prices",
      { kind: "sse" },
    ),
    [PINGED]: request(PINGED, "Pinged", "GET", "wss://{{chatHost}}/ws/pinged", {
      kind: "websocket",
      realtime: { ping_interval_s: 30 },
    }),
    [LONG]: request(LONG, "Long", "GET", LONG_URL, { kind: "websocket" }),
  };
}

function leaf(r: Json): Json {
  return {
    id: r.id,
    kind: "Request",
    name: r.name,
    method: r.method,
    url: r.url,
    request_kind: r.kind ?? "http",
    children: [],
  };
}

const TREE = {
  root: "/w",
  name: "proto-api",
  read_only: false,
  nodes: [
    {
      id: PROTOCOLS,
      kind: "Collection",
      name: "Protocols",
      method: null,
      url: null,
      request_kind: null,
      children: [CHAT, PRICES, PINGED, LONG].map((k) => leaf(requests()[k])),
    },
  ],
};

/** Listener counts on `session://<tab>` seen by each `session_open`. */
let heardAtOpen: number[] = [];

async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  heardAtOpen = [];
  await bootWorkspace({
    requests: requests(),
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      session_open: (a: Json) => {
        heardAtOpen.push(
          listenerTargets(`session://${arg(a, "tab_id")}`).length,
        );
        return null;
      },
      session_close: () => null,
      session_send: () => null,
      session_clear: () => null,
      session_message: () => ({
        format: "text",
        data: "",
        size: 0,
        truncated: false,
      }),
      ...handlers,
    },
  });
  await executeCommand("expand-all");
  await waitFor(() =>
    expect(
      document.querySelector(`[data-testid="tree-row"][data-id="${CHAT}"]`),
    ).not.toBeNull(),
  );
}

const one = (testid: string, root: ParentNode = document) =>
  root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const textOf = (el: Element | null | undefined) =>
  (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const settle = (ms = 100) => new Promise((r) => setTimeout(r, ms));
const activeTab = () => get(tabs).active!;
const pressed = (el: Element) =>
  ["aria-pressed", "aria-checked", "aria-selected"].some(
    (a) => el.getAttribute(a) === "true",
  );

/** Waits for `testid` under `root`. */
function find(
  testid: string,
  root: ParentNode = document,
): Promise<HTMLElement> {
  return waitFor(
    () => one(testid, root) ?? Promise.reject(new Error(`no ${testid}`)),
  );
}

/** Opens `rid` pinned and returns its realtime editor once shown. */
async function editorOf(rid: string): Promise<HTMLElement> {
  await openRequest(rid, true);
  return find("realtime-editor");
}

/** The option of segmented control `testid` reading `label`. */
async function option(testid: string, label: string): Promise<HTMLElement> {
  const group = await find(testid);
  const el = Array.from(
    group.querySelectorAll<HTMLElement>('button, [role="radio"], [role="tab"]'),
  ).find((b) => textOf(b) === label);
  if (!el) throw new Error(`${testid} has no option ${label}`);
  return el;
}

function handshake(subprotocol: string): Json {
  return {
    sent: responseView().sent,
    status: 101,
    reason: "Switching Protocols",
    headers: [],
    timing: timing(),
    tls: null,
    subprotocol,
    warnings: [],
  };
}

const at = (n: number) =>
  new Date(2026, 11, 13, 23, 11, 2, 114).getTime() * 1000 + n * 1000;
function message(
  n: number,
  dir: "sent" | "received" | "info",
  preview: string,
  kind = dir === "info" ? "open" : "text",
): Json {
  return {
    type: "message",
    seq: n,
    dir,
    at_unix_us: at(n),
    kind,
    preview,
    size: dir === "info" ? 0 : preview.length,
    sse_event: null,
    sse_id: null,
  };
}

const emit = (tab: string, event: Json) => emitEvent(`session://${tab}`, event);

/** Connects the shown request with its Connect button and delivers `open` (subprotocol `chat.v2`). */
async function goLive(el: HTMLElement): Promise<string> {
  const tab = activeTab();
  await fireEvent.click(await find("realtime-connect", el));
  await waitFor(() => expect(callCount("session_open")).toBe(1));
  await emit(tab, { type: "open", handshake: handshake("chat.v2") });
  await emit(tab, message(1, "info", "chat.v2"));
  await waitFor(() =>
    expect(textOf(one("realtime-status", el))).toContain(
      t("realtime-status-live"),
    ),
  );
  return tab;
}

/** The composer's text field: a plain field or a code editor. */
function composerField(): {
  el: HTMLElement;
  set(text: string): Promise<void>;
  get(): string;
} {
  const root = one("composer-text");
  if (!root) throw new Error("no composer-text");
  const plain =
    root instanceof HTMLTextAreaElement || root instanceof HTMLInputElement
      ? root
      : root.querySelector<HTMLTextAreaElement | HTMLInputElement>(
          "textarea, input",
        );
  if (plain) {
    return {
      el: plain,
      async set(text) {
        plain.focus();
        await fireEvent.input(plain, { target: { value: text } });
      },
      get: () => plain.value,
    };
  }
  const editable = root.matches("[contenteditable]")
    ? root
    : root.querySelector<HTMLElement>("[contenteditable]");
  const view = editable && EditorView.findFromDOM(editable);
  if (!view) throw new Error("composer-text holds no field");
  return {
    el: view.contentDOM,
    async set(text) {
      view.focus();
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: text },
      });
      await settle(0);
    },
    get: () => view.state.doc.toString(),
  };
}

/** Picks `label` from the Saved messages control: a pop-up, a native menu or an in-page menu. */
async function pickSaved(label: string) {
  const el = await find("composer-saved");
  const select =
    el instanceof HTMLSelectElement ? el : el.querySelector("select");
  if (select) {
    const opt = Array.from(select.options).find(
      (o) => o.textContent?.trim() === label,
    );
    if (!opt) throw new Error(`no saved option ${label}`);
    select.value = opt.value;
    await fireEvent.change(select, { target: { value: opt.value } });
    return;
  }
  const before = menus.length;
  await fireEvent.click(el);
  const item = await waitFor(() => {
    const entry = menus
      .slice(before)
      .flatMap((m) => m.items)
      .find(
        (i): i is Json => "label" in i && i.label === label && "action" in i,
      );
    if (entry) return () => entry.action();
    const dom = Array.from(
      document.querySelectorAll<HTMLElement>(
        '[role="menuitem"], [role="option"], [role="menuitemradio"]',
      ),
    ).find((x) => textOf(x) === label);
    if (dom) return () => fireEvent.click(dom);
    throw new Error(`no saved item ${label}`);
  });
  await item();
}

/** Saved-message labels the Saved messages control lists. */
async function savedLabels(): Promise<string[]> {
  const el = await find("composer-saved");
  const select =
    el instanceof HTMLSelectElement ? el : el.querySelector("select");
  if (select)
    return Array.from(select.options).map((o) => o.textContent?.trim() ?? "");
  const before = menus.length;
  await fireEvent.click(el);
  return waitFor(() => {
    const fromMenu = menus
      .slice(before)
      .flatMap((m) => m.items)
      .flatMap((i) => ("label" in i ? [i.label] : []));
    if (fromMenu.length) return fromMenu;
    const dom = Array.from(
      document.querySelectorAll<HTMLElement>(
        '[role="menuitem"], [role="option"], [role="menuitemradio"]',
      ),
    ).map(textOf);
    if (dom.length) return dom;
    throw new Error("Saved messages lists nothing");
  });
}

function realtimeEdits(rid: string): Json[] {
  return (calls("request_edit") as Json[]).filter(
    (a) => arg(a, "id") === rid && a.edit && "Realtime" in a.edit,
  );
}
const kindEdits = () =>
  (calls("request_edit") as Json[]).filter((a) => a.edit && "Kind" in a.edit);

/** The summary as `realtime-summary` renders it for `count` messages (any duration). */
function summaryPattern(count: number): RegExp {
  const MARK = "\u0001";
  const escaped = t("realtime-summary", { duration: MARK, count }).replace(
    /[.*+?^${}()|[\]\\]/g,
    "\\$&",
  );
  return new RegExp(escaped.replace(MARK, ".+").replace(/\s+/g, "\\s*"));
}

/** The ancestors of `el` up to (and including) `root`: the log's scroll container is one of them. */
function ancestors(el: HTMLElement, root: HTMLElement): HTMLElement[] {
  const out: HTMLElement[] = [];
  for (let p = el.parentElement; p; p = p.parentElement) {
    out.push(p);
    if (p === root) break;
  }
  return out;
}

const logRows = () => all("message-log-row");
const logRow = (n: number) =>
  logRows().find((r) => Number(r.dataset.seq) === n);

beforeEach(() => {
  setLang("en");
});

afterEach(() => {
  cleanup();
  setLang("en");
});

describe("request line", () => {
  it("the kind pop-up lists every kind and switches the request back to HTTP", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const kind = await find("realtime-request-kind", el);
    expect(faceLabel(kind)).toBe("WS");
    expect(await listLabels(kind)).toEqual(
      ["http", "graphql", "websocket", "sse", "grpc", "mcp", "socketio", "mqtt", "soap"].map((k) =>
        tr("en", `request-kind-${k}`),
      ),
    );
    await choose(kind, tr("en", "request-kind-http"));
    await waitFor(() =>
      expect(kindEdits()).toEqual([
        expect.objectContaining({ id: CHAT, edit: { Kind: "http" } }),
      ]),
    );
  });

  it("ac23_a_connect_listens_on_the_session_channel_before_session_open", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const connect = await find("realtime-connect", el);
    expect(textOf(connect)).toContain(t("realtime-connect"));
    const tab = activeTab();
    await fireEvent.click(connect);
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    expect(arg(lastCall("session_open"), "tab_id")).toBe(tab);
    expect(arg(lastCall("session_open"), "id")).toBe(CHAT);
    expect(heardAtOpen).toHaveLength(1);
    expect(heardAtOpen[0]).toBeGreaterThan(0);
  });

  it("ac23_b_open_shows_live_disconnect_subprotocol_and_a_summary_following_the_count", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    await waitFor(() =>
      expect(textOf(one("realtime-connect", el))).toContain(
        t("realtime-disconnect"),
      ),
    );
    const card = await find("connection-card", el);
    expect(textOf(card)).toContain(t("realtime-connection-subprotocol"));
    expect(textOf(card)).toContain("chat.v2");

    const before = get(sessions)[tab].count;
    await waitFor(() =>
      expect(textOf(one("realtime-summary", el))).toMatch(
        summaryPattern(before),
      ),
    );
    await emit(tab, message(2, "received", '{"type":"history","count":20}'));
    await emit(
      tab,
      message(
        3,
        "received",
        '{"type":"msg","from":"an","text":"deploy xong chưa?"}',
      ),
    );
    expect(get(sessions)[tab].count).toBe(before + 2);
    await waitFor(() =>
      expect(textOf(one("realtime-summary", el))).toMatch(
        summaryPattern(before + 2),
      ),
    );
  });

  it("ac23_c_disconnect_closes_and_closed_shows_closed_connect_and_an_info_row", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    await waitFor(() =>
      expect(textOf(one("realtime-connect", el))).toContain(
        t("realtime-disconnect"),
      ),
    );
    await fireEvent.click(one("realtime-connect", el)!);
    await waitFor(() => expect(callCount("session_close")).toBe(1));
    expect(arg(lastCall("session_close"), "tab_id")).toBe(tab);

    await emit(tab, message(2, "info", "", "close"));
    await emit(tab, {
      type: "closed",
      code: 4000,
      reason: "bye",
      by: { kind: "server" },
    });
    await waitFor(() =>
      expect(textOf(one("realtime-status", el))).toContain(
        t("realtime-status-closed"),
      ),
    );
    expect(textOf(one("realtime-connect", el))).toContain(
      t("realtime-connect"),
    );
    expect(textOf(one("realtime-connect", el))).not.toContain(
      t("realtime-disconnect"),
    );
    // AC-23.c "log có hàng info `Closed 4000 bye`": Fluent `realtime-log-closed` (Hợp đồng chung › Fluent).
    const closed = t("realtime-log-closed", { code: 4000, reason: "bye" });
    await waitFor(() =>
      expect(
        logRows().some(
          (r) => r.dataset.dir === "info" && textOf(r).includes(closed),
        ),
      ).toBe(true),
    );
  });

  it("ac23_h_reconnecting_shows_connecting", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    await emit(tab, { type: "reconnecting", attempt: 1, delay_ms: 1000 });
    await waitFor(() =>
      expect(textOf(one("realtime-status", el))).toContain(
        t("realtime-status-connecting"),
      ),
    );
  });

  it("ac23_h_a_busy_tab_shows_the_error_and_keeps_connect", async () => {
    await boot({
      session_open: () => {
        throw errorInfo("session.busy");
      },
    });
    const el = await editorOf(CHAT);
    await fireEvent.click(await find("realtime-connect", el));
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    await waitFor(() => expect(textOf(el)).toContain(tCode("session.busy")));
    expect(textOf(one("realtime-connect", el))).toContain(
      t("realtime-connect"),
    );
    expect(textOf(one("realtime-connect", el))).not.toContain(
      t("realtime-disconnect"),
    );
  });

  it("ac27_b_a_200_character_url_carries_the_full_url_as_title", async () => {
    expect(LONG_URL).toHaveLength(200);
    await boot();
    const el = await editorOf(LONG);
    const url = await find("realtime-url", el);
    expect(url.getAttribute("title")).toBe(LONG_URL);
  });
});

describe("kind switch", () => {
  it("ac20_e_sse_edits_the_kind_and_mqtt_and_socketio_can_be_picked", async () => {
    await boot();
    await editorOf(CHAT);
    const mqtt = await option("realtime-kind", t("realtime-kind-mqtt"));
    const socketio = await option("realtime-kind", t("realtime-kind-socketio"));
    // MQTT and Socket.IO can be picked: each has its own session dialect.
    expect(mqtt.getAttribute("aria-disabled")).not.toBe("true");
    expect(socketio.getAttribute("aria-disabled")).not.toBe("true");

    await fireEvent.click(
      await option("realtime-kind", t("realtime-kind-sse")),
    );
    await waitFor(() =>
      expect(kindEdits()).toEqual([
        expect.objectContaining({ id: CHAT, edit: { Kind: "sse" } }),
      ]),
    );
  });

  it("ac25_e_the_kind_switch_follows_the_arrow_keys", async () => {
    await boot();
    await editorOf(CHAT);
    const ws = await option("realtime-kind", t("realtime-kind-websocket"));
    // Hợp đồng: kind dùng `Segmented` sẵn có (radio-group: ↑/↓/←/→ chọn ngay option bật kế tiếp, gọi
    // `onchange`). In the order WebSocket · SSE · MQTT · Socket.IO, the next enabled option
    // after WebSocket is SSE; `onchange` → `request_edit(Kind sse)` (AC-20.e).
    await fireEvent.keyDown(ws, { key: "ArrowRight" });
    await waitFor(() =>
      expect(kindEdits()).toEqual([
        expect.objectContaining({ id: CHAT, edit: { Kind: "sse" } }),
      ]),
    );
  });

  it("ac23_f_sse_has_no_composer_and_the_switch_on_sse", async () => {
    await boot();
    const el = await editorOf(PRICES);
    const sse = await option("realtime-kind", t("realtime-kind-sse"));
    await waitFor(() => expect(pressed(sse)).toBe(true));
    expect(
      pressed(await option("realtime-kind", t("realtime-kind-websocket"))),
    ).toBe(false);
    for (const key of ["realtime-kind-mqtt", "realtime-kind-socketio"]) {
      expect(
        (await option("realtime-kind", t(key))).getAttribute("aria-disabled"),
        key,
      ).not.toBe("true");
    }
    expect(one("composer", el)).toBeNull();
  });
});

describe("composer", () => {
  const TEXT = '{"type":"msg","text":"ok, rollout 20%"}';

  it("ac23_d_json_send_calls_session_send_with_format_and_text", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    await fireEvent.click(
      await option("composer-format", t("realtime-composer-json")),
    );
    await composerField().set(TEXT);
    await fireEvent.click(await find("composer-send", el));
    await waitFor(() => expect(callCount("session_send")).toBe(1));
    expect(arg(lastCall("session_send"), "tab_id")).toBe(tab);
    expect(lastCall("session_send").message).toEqual({
      format: "json",
      text: TEXT,
    });
  });

  it("ac23_d_invalid_json_shows_the_translated_error_on_the_composer_and_adds_no_row", async () => {
    const detail = { line: "1", column: "9" };
    await boot({
      session_send: () => {
        throw errorInfo("ws.json_invalid", detail);
      },
    });
    const el = await editorOf(CHAT);
    await goLive(el);
    const rowsBefore = logRows().length;
    await fireEvent.click(
      await option("composer-format", t("realtime-composer-json")),
    );
    await composerField().set('{"type":');
    await fireEvent.click(await find("composer-send", el));
    await waitFor(() => expect(callCount("session_send")).toBe(1));
    const composer = await find("composer", el);
    await waitFor(() =>
      expect(textOf(composer.querySelector(".err"))).toContain(
        tCode("ws.json_invalid", detail),
      ),
    );
    expect(logRows()).toHaveLength(rowsBefore);
  });

  it("ac19_f_mod_enter_in_the_composer_of_an_open_websocket_sends_once", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    await composerField().set("hello");
    press("Enter", { mod: true }, composerField().el);
    await waitFor(() => expect(callCount("session_send")).toBe(1));
    await settle();
    expect(callCount("session_send")).toBe(1);
    expect(callCount("session_open")).toBe(1);
    expect(arg(lastCall("session_send"), "tab_id")).toBe(tab);
    expect(lastCall("session_send").message).toEqual(
      expect.objectContaining({ text: "hello" }),
    );
  });

  it("ac23_e_saved_messages_list_fill_the_composer_and_save_current_edits_realtime_messages", async () => {
    await boot();
    await editorOf(CHAT);
    expect(await savedLabels()).toEqual(
      expect.arrayContaining(["ping", "subscribe"]),
    );

    await pickSaved("ping");
    await waitFor(() => expect(composerField().get()).toBe('{"type":"ping"}'));
    expect(
      pressed(await option("composer-format", t("realtime-composer-json"))),
    ).toBe(true);

    await composerField().set('{"type":"hello"}');
    const dialogs = document.querySelectorAll('[role="dialog"]').length;
    await pickSaved(t("realtime-composer-save"));
    const sheet = await waitFor(() => {
      const found = document.querySelectorAll<HTMLElement>('[role="dialog"]');
      if (found.length <= dialogs) throw new Error("no name sheet");
      return found[found.length - 1];
    });
    const name = sheet.querySelector<HTMLInputElement>("input");
    if (!name) throw new Error("the name sheet has no field");
    name.focus();
    await fireEvent.input(name, { target: { value: "greet" } });
    // Confirm the sheet: its form, else Enter, else its default action (a sheet's last button).
    const edits = realtimeEdits(CHAT).length;
    if (name.form) await fireEvent.submit(name.form);
    else await fireEvent.keyDown(name, { key: "Enter" });
    await settle();
    if (realtimeEdits(CHAT).length === edits && sheet.isConnected) {
      const buttons = sheet.querySelectorAll<HTMLElement>("button");
      if (buttons.length) await fireEvent.click(buttons[buttons.length - 1]);
    }
    await waitFor(() =>
      expect(realtimeEdits(CHAT).at(-1)?.edit.Realtime.messages).toEqual([
        ...SAVED,
        { name: "greet", format: "json", text: '{"type":"hello"}' },
      ]),
    );
  });
});

describe("connection card", () => {
  it("sits_in_the_log_aside_before_any_message_is_selected_with_the_composer_under_the_rows", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const log = await find("message-log", el);
    const card = await find("connection-card", log);
    expect(card.closest("aside")).not.toBeNull();
    expect(one("message-detail", el)).toBeNull();
    const composer = await find("composer", log);
    expect(composer.closest("aside")).toBeNull();
    const rows = log.querySelector('[role="listbox"]')!;
    expect(rows.compareDocumentPosition(composer) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("sse_keeps_the_connection_card_in_the_aside_without_a_composer", async () => {
    await boot();
    const el = await editorOf(PRICES);
    const card = await find("connection-card", el);
    expect(card.closest("aside")).not.toBeNull();
    expect(one("composer", el)).toBeNull();
  });

  it("ac23_g_ping_every_30_edits_ping_interval_keeping_the_saved_messages", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const ping = await find("connection-ping", el);
    const input =
      ping instanceof HTMLInputElement ? ping : ping.querySelector("input")!;
    input.focus();
    await fireEvent.input(input, { target: { value: "30" } });
    await fireEvent.change(input, { target: { value: "30" } });
    await fireEvent.blur(input);
    // `RequestEdit::Realtime(Option<RealtimeSpec>)` replaces `realtime` whole (Hợp đồng chung › Model,
    // D33), so the edit must carry the saved messages along or it would delete them.
    await waitFor(() =>
      expect(realtimeEdits(CHAT).at(-1)?.edit.Realtime).toEqual(
        expect.objectContaining({ ping_interval_s: 30, messages: SAVED }),
      ),
    );
  });

  it("ac23_g_an_empty_ping_every_edits_ping_interval_to_none", async () => {
    await boot();
    const el = await editorOf(PINGED);
    const ping = await find("connection-ping", el);
    const input =
      ping instanceof HTMLInputElement ? ping : ping.querySelector("input")!;
    await waitFor(() => expect(input.value).toBe("30"));
    input.focus();
    await fireEvent.input(input, { target: { value: "" } });
    await fireEvent.change(input, { target: { value: "" } });
    await fireEvent.blur(input);
    await waitFor(() => expect(realtimeEdits(PINGED)).not.toHaveLength(0));
    expect(
      realtimeEdits(PINGED).at(-1)!.edit.Realtime.ping_interval_s ?? null,
    ).toBeNull();
  });

  it("ac23_g_reconnect_automatically_on_edits_reconnect_true", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const sw = await find("connection-reconnect", el);
    const target =
      sw instanceof HTMLInputElement || sw.getAttribute("role") === "switch"
        ? sw
        : (sw.querySelector<HTMLElement>('input, [role="switch"]') ?? sw);
    await fireEvent.click(target);
    await waitFor(() =>
      expect(realtimeEdits(CHAT).at(-1)?.edit.Realtime).toEqual(
        expect.objectContaining({ reconnect: true }),
      ),
    );
  });
});

describe("config strip", () => {
  it("ac23_i_headers_auth_settings_fold_and_open_on_the_kv_table_and_auth_editor", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const toggle = await find("realtime-config-toggle", el);
    // AC-23.i: the strip is folded ("dải tab gập") and only "mở ra" shows the tables.
    // Hợp đồng: bảng header là `KvTable` (`data-testid="kv-table"`), auth là `AuthEditor`
    // (`data-testid="auth-editor"`).
    expect(one("kv-table", el)).toBeNull();
    expect(one("auth-editor", el)).toBeNull();
    await fireEvent.click(toggle);
    const tabOf = (name: string) =>
      waitFor(
        () =>
          Array.from(el.querySelectorAll<HTMLElement>('[role="tab"]')).find(
            (x) => textOf(x).startsWith(name),
          ) ?? Promise.reject(new Error(`no ${name} tab`)),
      );
    // Hợp đồng: dải tab Headers/Auth/Settings: `role="tab"`, nhãn là key sẵn có của HTTP editor
    // (`editor-tab-headers|auth|settings`, như `RequestTabs`); a label may be followed by a count.
    await tabOf(t("editor-tab-settings"));
    await fireEvent.click(await tabOf(t("editor-tab-headers")));
    await find("kv-table", el);
    await fireEvent.click(await tabOf(t("editor-tab-auth")));
    await find("auth-editor", el);
  });
});

describe("message log", () => {
  it("ac24_d_the_log_follows_new_rows_at_the_bottom_stops_when_scrolled_up_and_resumes", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    const log = await find("message-log", el);
    for (let n = 2; n <= 60; n++)
      await emit(tab, message(n, "received", `line ${n}`));
    await waitFor(() => expect(logRow(60)).toBeDefined());

    // Following moved the log's scroll container down to its newest row; its position is measured.
    const scroller = await waitFor(() => {
      const found = ancestors(logRows()[0], log).find((s) => s.scrollTop > 0);
      if (!found) throw new Error("the log did not scroll to its newest row");
      return found;
    });
    const followed = scroller.scrollTop;

    // Scrolled up halfway: a new row leaves the position alone.
    const up = Math.floor(followed / 2);
    scroller.scrollTop = up;
    await fireEvent.scroll(scroller);
    await emit(tab, message(61, "received", "line 61"));
    flushSync();
    await settle(0);
    expect(scroller.scrollTop).toBe(up);

    // Back at the bottom (past the end, which a browser clamps): following again.
    scroller.scrollTop = Math.max(scroller.scrollHeight, 2 * followed);
    await fireEvent.scroll(scroller);
    await emit(tab, message(62, "received", "line 62"));
    await waitFor(() => expect(logRow(62)).toBeDefined());
    expect(scroller.scrollTop).toBeGreaterThan(up);
  });

  it("ac25_e_the_log_rows_in_the_editor_have_an_accessible_name", async () => {
    await boot();
    const el = await editorOf(CHAT);
    await goLive(el);
    const log = await find("message-log", el);
    const row = await waitFor(
      () => logRows()[0] ?? Promise.reject(new Error("no log row")),
    );
    // AC-25.e "bảng log có `aria-label`": the element holding the rows (any wording).
    const labelled = ancestors(row, log).find((a) =>
      a.hasAttribute("aria-label"),
    );
    expect(labelled?.getAttribute("aria-label")?.trim()).toBeTruthy();
  });

  it("ac25_e_the_status_pill_is_polite_live", async () => {
    await boot();
    const el = await editorOf(CHAT);
    await goLive(el);
    // AC-25.e "pill trạng thái `aria-live="polite"`": on the pill or a wrapper of it inside the editor.
    const pill = one("realtime-status", el)!;
    const live = pill.closest("[aria-live]");
    expect(live && el.contains(live)).toBe(true);
    expect(live!.getAttribute("aria-live")).toBe("polite");
  });
});

describe("Vietnamese", () => {
  it("ac25_d_the_realtime_editor_reads_in_vietnamese", async () => {
    await boot();
    setLang("vi");
    const el = await editorOf(CHAT);
    await waitFor(() =>
      expect(textOf(one("realtime-connect", el))).toContain(
        tr("vi", "realtime-connect"),
      ),
    );
    await goLive(el);
    expect(textOf(one("realtime-status", el))).toContain(
      tr("vi", "realtime-status-live"),
    );
    const filter = await find("message-log-filter", el);
    const input =
      filter instanceof HTMLInputElement
        ? filter
        : filter.querySelector("input")!;
    expect([input.placeholder, input.getAttribute("aria-label")]).toContain(
      tr("vi", "realtime-log-filter"),
    );
  });
});

describe("summary under a log filter", () => {
  it("counts the messages the filter shows, and every message again once it is cleared", async () => {
    await boot();
    const el = await editorOf(CHAT);
    const tab = await goLive(el);
    await emit(tab, message(2, "received", "alpha"));
    await emit(tab, message(3, "sent", "beta"));
    await emit(tab, message(4, "received", "alphabet"));
    const total = get(sessions)[tab].count;
    await waitFor(() => expect(textOf(one("realtime-summary", el))).toMatch(summaryPattern(total)));

    const filter = await find("message-log-filter", el);
    const input = filter instanceof HTMLInputElement ? filter : filter.querySelector("input")!;
    await fireEvent.input(input, { target: { value: "alpha" } });
    await waitFor(() => expect(textOf(one("realtime-summary", el))).toMatch(summaryPattern(2)));

    await fireEvent.input(input, { target: { value: "" } });
    await waitFor(() => expect(textOf(one("realtime-summary", el))).toMatch(summaryPattern(total)));
  });
});
