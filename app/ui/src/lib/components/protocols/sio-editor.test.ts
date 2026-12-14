// The request pane of a Socket.IO request: the kind switch, the composer (event, arguments, Ack,
// saved emits), the Connection card (path, namespace, sid, auth, reconnect), the log's event chips,
// ack labels and Socket.IO info rows, the listener chips and the status pill.
//
// Clause → test:
//   AC-20.a kind switch                ac20_a_*
//   AC-20.b composer fields            ac20_b_*
//   AC-20.c Send / Mod+Enter emits     ac20_c_*
//   AC-20.d refused emit               ac20_d_*
//   AC-20.e saved emits                ac20_e_*
//   AC-20.f Connection card            ac20_f_*
//   AC-20.g log rows                   ac20_g_*
//   AC-20.h listener chips             ac20_h_*
//   AC-20.i status pill                ac20_i_*
//   AC-22.c Vietnamese labels          ac22_c_*
//   AC-24.b long names carry a title   ac24_b_*

import { EditorView } from "@codemirror/view";
import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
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
  openRequest,
  press,
  request,
  responseView,
  timing,
  tr,
  type Json,
} from "../../../../tests/acceptance/harness";
import { executeCommand } from "../../commands";
import { setLang, t, tCode } from "../../i18n";
import { tabs } from "../../stores/tabs";

const id = (s: string) => `01HXSIOE${s}`.padEnd(26, "0");
const PROTOCOLS = id("C1");
const SIO = id("R1");
const CHAT = id("R2");

const JOIN = { name: "Join ops", event: "join", args: '["ops"]', ack: true };

function requests(): Record<string, Json> {
  return {
    [SIO]: request(
      SIO,
      "SIO Notifications",
      "GET",
      "http://{{sioHost}}/admin",
      {
        kind: "socketio",
        socketio: { listeners: ["notify"], messages: [JOIN] },
      },
    ),
    [CHAT]: request(CHAT, "Chat stream", "GET", "wss://{{chatHost}}/ws/chat", {
      kind: "websocket",
    }),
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
      children: [SIO, CHAT].map((k) => leaf(requests()[k])),
    },
  ],
};

async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  await bootWorkspace({
    requests: requests(),
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      session_open: () => null,
      session_close: () => null,
      session_emit: () => null,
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
      document.querySelector(`[data-testid="tree-row"][data-id="${SIO}"]`),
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

function find(
  testid: string,
  root: ParentNode = document,
): Promise<HTMLElement> {
  return waitFor(
    () => one(testid, root) ?? Promise.reject(new Error(`no ${testid}`)),
  );
}

async function editorOf(rid: string): Promise<HTMLElement> {
  await openRequest(rid, true);
  // The editor is loaded on demand: the first one in a run takes a while.
  return waitFor(
    () =>
      one("realtime-editor") ?? Promise.reject(new Error("no realtime-editor")),
    { timeout: 5000 },
  );
}

async function option(testid: string, label: string): Promise<HTMLElement> {
  const group = await find(testid);
  const el = Array.from(
    group.querySelectorAll<HTMLElement>('button, [role="radio"], [role="tab"]'),
  ).find((b) => textOf(b) === label);
  if (!el) throw new Error(`${testid} has no option ${label}`);
  return el;
}

/** The input under (or at) `testid`. */
function inputOf(testid: string): HTMLInputElement | HTMLTextAreaElement {
  const el = one(testid);
  if (!el) throw new Error(`no ${testid}`);
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)
    return el;
  const inner = el.querySelector<HTMLInputElement | HTMLTextAreaElement>(
    "input, textarea",
  );
  if (!inner) throw new Error(`${testid} holds no field`);
  return inner;
}

/** The Saved messages pop-up's native select. */
function savedSelect(): HTMLSelectElement {
  const el = one("composer-saved");
  const select =
    el instanceof HTMLSelectElement ? el : el?.querySelector("select");
  if (!select) throw new Error("no composer-saved select");
  return select;
}

/** The code editor of `sio-args`. */
function argsView(): EditorView {
  const root = one("sio-args");
  const editable = root?.querySelector<HTMLElement>("[contenteditable]");
  const view = editable && EditorView.findFromDOM(editable);
  if (!view) throw new Error("sio-args holds no code editor");
  return view;
}

async function setArgs(text: string) {
  const view = argsView();
  view.focus();
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: text },
  });
  await settle(0);
}

async function setField(testid: string, value: string) {
  const el = inputOf(testid);
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

const socketioEdits = (): Json[] =>
  (calls("request_edit") as Json[]).filter(
    (a) => arg(a, "id") === SIO && a.edit && "Socketio" in a.edit,
  );
const lastSocketio = () => socketioEdits().at(-1)!.edit.Socketio;

const at = (n: number) =>
  new Date(2026, 11, 14, 9, 30, 0, 0).getTime() * 1000 + n * 1000;
function row(
  n: number,
  dir: "sent" | "received" | "info",
  kind: string,
  preview: string,
  patch: Json = {},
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
    ...patch,
  };
}

function handshake(): Json {
  return {
    sent: responseView().sent,
    status: 101,
    reason: "Switching Protocols",
    headers: [],
    timing: timing(),
    tls: null,
    subprotocol: null,
    warnings: [],
  };
}

const emit = (tab: string, event: Json) => emitEvent(`session://${tab}`, event);

/** Connects the shown request; the engine's `open` and its info row (namespace `/admin`, sid `s-1`). */
async function goLive(el: HTMLElement): Promise<string> {
  const tab = activeTab();
  await fireEvent.click(await find("realtime-connect", el));
  await waitFor(() => expect(callCount("session_open")).toBe(1));
  await emit(tab, { type: "open", handshake: handshake() });
  await emit(tab, row(1, "info", "open", "s-1", { event: "/admin" }));
  await waitFor(() =>
    expect(textOf(one("realtime-status", el))).toContain(
      t("realtime-status-live"),
    ),
  );
  return tab;
}

beforeEach(() => setLang("en"));
afterEach(() => {
  cleanup();
  setLang("en");
});

describe("kind switch", () => {
  it("ac20_a_socketio_can_be_picked_and_mqtt_stays_disabled", async () => {
    await boot();
    await editorOf(CHAT);
    const socketio = await option("realtime-kind", t("realtime-kind-socketio"));
    expect(socketio.getAttribute("aria-disabled")).not.toBe("true");
    expect(
      (await option("realtime-kind", t("realtime-kind-mqtt"))).getAttribute(
        "aria-disabled",
      ),
    ).toBe("true");
    await fireEvent.click(socketio);
    await waitFor(() =>
      expect(
        (calls("request_edit") as Json[]).filter(
          (a) => a.edit && "Kind" in a.edit,
        ),
      ).toEqual([
        expect.objectContaining({ id: CHAT, edit: { Kind: "socketio" } }),
      ]),
    );
  });
});

describe("composer", () => {
  it("ac20_b_the_socketio_composer_has_event_args_and_an_ack_switch_and_no_format", async () => {
    await boot();
    const el = await editorOf(SIO);
    await find("sio-event", el);
    expect(one("sio-args", el)).not.toBeNull();
    expect(inputOf("sio-ack").getAttribute("role")).toBe("switch");
    expect(one("composer-format", el)).toBeNull();
  });

  it("ac20_c_send_emits_the_event_its_args_text_and_ack", async () => {
    await boot();
    const el = await editorOf(SIO);
    const tab = await goLive(el);
    await setField("sio-event", "join");
    await setArgs('["ops"]');
    await fireEvent.click(inputOf("sio-ack"));
    await fireEvent.click(await find("composer-send", el));
    await waitFor(() => expect(callCount("session_emit")).toBe(1));
    expect(arg(lastCall("session_emit"), "tab_id")).toBe(tab);
    expect(lastCall("session_emit").emit).toEqual({
      event: "join",
      args: '["ops"]',
      ack: true,
    });
  });

  it("ac20_c_mod_enter_in_the_args_emits", async () => {
    await boot();
    const el = await editorOf(SIO);
    await goLive(el);
    await setField("sio-event", "join");
    await setArgs('["ops"]');
    await fireEvent.click(inputOf("sio-ack"));
    argsView().focus();
    press("Enter", { mod: true }, argsView().contentDOM);
    await waitFor(() => expect(callCount("session_emit")).toBe(1));
    expect(lastCall("session_emit").emit).toEqual({
      event: "join",
      args: '["ops"]',
      ack: true,
    });
  });

  it("ac20_d_a_refused_emit_shows_the_translated_error_and_the_ui_does_not_check_json", async () => {
    await boot({
      session_emit: () => {
        throw errorInfo("sio.emit_invalid", { reason: "not_array" });
      },
    });
    const el = await editorOf(SIO);
    await goLive(el);
    await setField("sio-event", "join");
    // Not an array: the composer sends it as typed, the engine refuses it.
    await setArgs('{"room":"ops"}');
    await fireEvent.click(await find("composer-send", el));
    await waitFor(() => expect(callCount("session_emit")).toBe(1));
    expect(lastCall("session_emit").emit.args).toBe('{"room":"ops"}');
    const error = await find("sio-error", el);
    expect(textOf(error)).toBe(
      tCode("sio.emit_invalid", { reason: "not_array" }),
    );
  });

  it("ac20_e_saved_emits_fill_the_composer_and_save_current_adds_one", async () => {
    await boot();
    const el = await editorOf(SIO);
    await find("sio-event", el);
    const select = savedSelect();
    const saved = Array.from(select.options);
    const join = saved.find((o) => textOf(o) === "Join ops");
    expect(join).toBeDefined();
    select.value = join!.value;
    await fireEvent.change(select, { target: { value: join!.value } });
    await waitFor(() => expect(inputOf("sio-event").value).toBe("join"));
    expect(argsView().state.doc.toString()).toBe('["ops"]');
    expect((inputOf("sio-ack") as HTMLInputElement).checked).toBe(true);

    await setField("sio-event", "leave");
    const save = Array.from(savedSelect().options).find(
      (o) => textOf(o) === t("realtime-composer-save"),
    )!;
    const pop = savedSelect();
    pop.value = save.value;
    await fireEvent.change(pop, { target: { value: save.value } });
    const name = await waitFor(() => {
      const field = document.querySelector<HTMLInputElement>(
        '[role="dialog"] input, dialog input',
      );
      if (!field) throw new Error("no name sheet");
      return field;
    });
    await fireEvent.input(name, { target: { value: "Leave ops" } });
    await fireEvent.keyDown(name, { key: "Enter" });
    await waitFor(() => expect(socketioEdits()).toHaveLength(1));
    expect(lastSocketio().messages).toEqual([
      JOIN,
      { name: "Leave ops", event: "leave", args: '["ops"]', ack: true },
    ]);
    expect(lastSocketio().listeners).toEqual(["notify"]);
  });
});

describe("connection card", () => {
  it("ac20_f_path_auth_reconnect_edit_the_spec_and_namespace_sid_come_from_the_open_row", async () => {
    await boot();
    const el = await editorOf(SIO);
    const path = inputOf("sio-path");
    await find("sio-path", el);
    expect(path.getAttribute("placeholder")).toBe("/socket.io/");
    expect(one("connection-ping", el)).toBeNull();
    // Before `open` the namespace reads `/`.
    expect(textOf(one("sio-namespace", el))).toBe("/");
    expect(
      one("sio-namespace", el)?.querySelector("input, textarea"),
    ).toBeNull();

    await setField("sio-path", "/rt/");
    await waitFor(() => expect(socketioEdits()).toHaveLength(1));
    expect(lastSocketio().path).toBe("/rt/");

    await setField("sio-auth", '{"token":"{{token}}"}');
    await waitFor(() => expect(socketioEdits()).toHaveLength(2));
    expect(lastSocketio().auth).toBe('{"token":"{{token}}"}');

    const reconnect = inputOf("connection-reconnect") as HTMLInputElement;
    expect(reconnect.checked).toBe(true);
    await fireEvent.click(reconnect);
    await waitFor(() => expect(socketioEdits()).toHaveLength(3));
    expect(lastSocketio().reconnect).toBe(false);

    await goLive(el);
    await waitFor(() =>
      expect(textOf(one("sio-namespace", el))).toBe("/admin"),
    );
    expect(textOf(one("sio-sid", el))).toBe("s-1");
  });
});

describe("log", () => {
  it("ac20_g_event_chip_ack_label_sio_open_and_ack_timeout_rows", async () => {
    await boot();
    const el = await editorOf(SIO);
    const tab = await goLive(el);
    await emit(
      tab,
      row(2, "received", "event", '[{"level":"warn"}]', { event: "notify" }),
    );
    await emit(tab, row(3, "received", "ack", '["ok"]', { ack_id: 1 }));
    await emit(
      tab,
      row(4, "info", "ack", "", { ack_id: 2, event: "sio.ack_timeout" }),
    );
    await waitFor(() => expect(all("message-log-row", el)).toHaveLength(4));
    const rows = all("message-log-row", el);
    expect(textOf(rows[0])).toContain(
      t("realtime-log-sio-open", { namespace: "/admin", sid: "s-1" }),
    );
    expect(textOf(rows[0])).toContain("/admin · sid s-1");
    expect(textOf(one("message-log-event", rows[1]))).toBe("notify");
    expect(textOf(one("message-log-ack", rows[2]))).toBe("ack 1");
    expect(textOf(one("message-log-ack", rows[2]))).toBe(
      t("realtime-log-ack", { id: "1" }),
    );
    expect(textOf(rows[3])).toContain(tCode("sio.ack_timeout", { id: "2" }));
  });

  it("ac20_h_listener_chips_filter_the_log_and_add_a_listener", async () => {
    await boot();
    const el = await editorOf(SIO);
    const tab = await goLive(el);
    await emit(tab, row(2, "received", "event", "[1]", { event: "notify" }));
    await emit(tab, row(3, "received", "event", "[2]", { event: "price" }));
    await waitFor(() =>
      expect(all("sio-listener", el).map(textOf)).toEqual(["notify", "price"]),
    );
    expect(one("sio-listeners", el)).not.toBeNull();

    const notify = all("sio-listener", el)[0];
    await fireEvent.click(notify);
    await waitFor(() =>
      expect(notify.getAttribute("aria-pressed")).toBe("true"),
    );
    await waitFor(() => expect(all("message-log-row", el)).toHaveLength(1));
    expect(
      textOf(one("message-log-event", all("message-log-row", el)[0])),
    ).toBe("notify");
    await fireEvent.click(notify);
    await waitFor(() => expect(all("message-log-row", el)).toHaveLength(3));
    expect(notify.getAttribute("aria-pressed")).toBe("false");

    const add = inputOf("sio-listener-add");
    add.focus();
    await fireEvent.input(add, { target: { value: "alert" } });
    await fireEvent.keyDown(add, { key: "Enter" });
    await waitFor(() => expect(socketioEdits()).toHaveLength(1));
    expect(lastSocketio().listeners).toEqual(["notify", "alert"]);
    expect(lastSocketio().messages).toEqual([JOIN]);
  });
});

describe("status", () => {
  it("ac20_i_connecting_after_session_open_until_open_then_live", async () => {
    await boot();
    const el = await editorOf(SIO);
    const tab = activeTab();
    await fireEvent.click(await find("realtime-connect", el));
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    await settle(30);
    expect(textOf(one("realtime-status", el))).toBe(
      t("realtime-status-connecting"),
    );
    await emit(tab, { type: "open", handshake: handshake() });
    await waitFor(() =>
      expect(textOf(one("realtime-status", el))).toBe(
        t("realtime-status-live"),
      ),
    );
  });
});

describe("language and layout", () => {
  it("ac22_c_socketio_labels_read_in_vietnamese_and_server_names_stay", async () => {
    await boot();
    setLang("vi");
    const el = await editorOf(SIO);
    const tab = await goLive(el);
    await emit(tab, row(2, "received", "event", "[1]", { event: "notify" }));
    await waitFor(() => expect(one("message-log-event", el)).not.toBeNull());
    const text = textOf(el);
    for (const key of [
      "sio-event",
      "sio-args",
      "sio-ack",
      "sio-path",
      "sio-namespace",
    ]) {
      expect(tr("vi", key), key).not.toBe(tr("en", key));
      expect(text, key).toContain(tr("vi", key));
    }
    expect(textOf(one("message-log-event", el))).toBe("notify");
    expect(textOf(one("sio-namespace", el))).toBe("/admin");
  });

  it("ac24_b_a_120_character_event_and_a_long_namespace_carry_their_full_name_as_title", async () => {
    const event = "e".repeat(120);
    const namespace = `/${"n".repeat(119)}`;
    await boot();
    const el = await editorOf(SIO);
    const tab = activeTab();
    await fireEvent.click(await find("realtime-connect", el));
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    await emit(tab, { type: "open", handshake: handshake() });
    await emit(tab, row(1, "info", "open", "s-1", { event: namespace }));
    await emit(tab, row(2, "received", "event", "[1]", { event }));
    const chip = await find("message-log-event", el);
    expect(chip.getAttribute("title")).toBe(event);
    await waitFor(() =>
      expect(one("sio-namespace", el)?.getAttribute("title")).toBe(namespace),
    );
  });
});
