// The Realtime editor of `SIO Notifications` (Fixture GUI `realtime-sio`): the Socket.IO segment, the
// event / args / Ack composer and `session_emit`, its error line, saved emits, the connection card
// (Path, Namespace, sid, Auth, Reconnect), event and ack chips in the log, listener chips that filter
// the log, and the status pill.
//
// | Clause      | Tests |
// | AC-20.a–i   | ac20_* |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { errorInfo, press } from "../harness";
import {
  byTestId,
  control,
  emitAll,
  find,
  isOn,
  lastCall,
  logRowEls,
  one,
  openRequest,
  pick,
  setText,
  settle,
  text,
  tr,
  valueOf,
} from "../m7a/helpers";
import {
  JOIN_OPS,
  P,
  S,
  bootDialects,
  connectSio,
  dialectMessage,
  editsOf,
  inputIn,
  openEvent,
  setSwitch,
  sioLive,
  switchIn,
  switchOn,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const status = () => text(one("realtime-status"));

/** The last `RequestEdit::Socketio` value sent. */
const lastSio = (): Json => editsOf("Socketio").at(-1);

/** Commits a text field: `setText`, then `blur` on its input when it has one. */
async function commitText(el: HTMLElement, value: string): Promise<void> {
  await setText(el, value);
  const field = el.matches("input, textarea")
    ? el
    : el.querySelector<HTMLElement>("input, textarea");
  if (field && !field.closest(".cm-editor")) await fireEvent.blur(field);
  else {
    const cm = el.querySelector<HTMLElement>(".cm-content");
    if (cm) await fireEvent.blur(cm);
  }
}

function listenerChip(name: string): HTMLElement {
  const chip = byTestId("sio-listener").find((c) => text(c) === name);
  if (!chip)
    throw new Error(
      `no listener chip ${name} in ${byTestId("sio-listener").map(text).join(" | ")}`,
    );
  return chip;
}

describe("AC-20 RealtimeEditor for Socket.IO", () => {
  it("ac20_a_socketio_segment_is_enabled_and_mqtt_disabled", async () => {
    await bootDialects();
    await openRequest(S.sio, true);
    const seg = await find("realtime-kind");
    const sio = control(seg, tr("en", "realtime-kind-socketio"));
    expect(sio.getAttribute("aria-disabled")).not.toBe("true");
    expect(isOn(sio)).toBe(true);
    expect(
      control(seg, tr("en", "realtime-kind-mqtt")).getAttribute(
        "aria-disabled",
      ),
    ).toBe("true");
  });

  it("ac20_a_choosing_socketio_on_a_websocket_request_edits_the_kind", async () => {
    await bootDialects();
    await openRequest(P.chat, true);
    const seg = await find("realtime-kind");
    await pick(seg, tr("en", "realtime-kind-socketio"));
    await waitFor(() => expect(editsOf("Kind")).toEqual(["socketio"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.chat,
      edit: { Kind: "socketio" },
    });
  });

  it("ac20_b_composer_has_event_args_and_an_ack_switch_without_format", async () => {
    await bootDialects();
    await sioLive();
    await find("sio-event");
    await find("sio-args");
    const ack = await find("sio-ack");
    expect(switchIn(ack).getAttribute("role")).toBe("switch");
    expect(one("composer-format")).toBeNull();
  });

  it("ac20_c_send_emits_join_with_ack", async () => {
    await bootDialects();
    const tab = await sioLive();
    await setText(await find("sio-event"), "join");
    await setText(await find("sio-args"), '["ops"]');
    await setSwitch(await find("sio-ack"), true);
    await fireEvent.click(await find("composer-send"));
    await waitFor(() => expect(lastCall("session_emit")).toBeDefined());
    expect(lastCall("session_emit")).toEqual({
      tabId: tab,
      emit: { event: "join", args: '["ops"]', ack: true },
    });
  });

  it("ac20_c_mod_enter_in_the_args_emits", async () => {
    await bootDialects();
    const tab = await sioLive();
    await setText(await find("sio-event"), "join");
    const args = await find("sio-args");
    await setText(args, '["ops"]');
    await setSwitch(await find("sio-ack"), true);
    const target =
      args.querySelector<HTMLElement>(".cm-content, input, textarea") ?? args;
    target.focus();
    press("Enter", { mod: true }, target);
    await waitFor(() => expect(lastCall("session_emit")).toBeDefined());
    expect(lastCall("session_emit")).toEqual({
      tabId: tab,
      emit: { event: "join", args: '["ops"]', ack: true },
    });
  });

  it("ac20_d_emit_invalid_shows_the_fluent_text_in_sio_error", async () => {
    await bootDialects({
      handlers: {
        session_emit: () => {
          throw errorInfo("sio.emit_invalid", { reason: "not_array" });
        },
      },
    });
    await sioLive();
    await setText(await find("sio-event"), "join");
    await setText(await find("sio-args"), '{"a":1}');
    await fireEvent.click(await find("composer-send"));
    const err = await find("sio-error");
    await waitFor(() =>
      expect(text(err)).toContain(
        tr("en", "sio-emit_invalid", { reason: "not_array" }),
      ),
    );
  });

  it("ac20_e_saved_emits_fill_the_composer_and_save_adds_one", async () => {
    await bootDialects();
    await sioLive();
    const saved = await find("composer-saved");
    const names = saved.querySelector("select")
      ? Array.from(saved.querySelectorAll("option")).map((o) => text(o))
      : [text(saved)];
    expect(names.join(" | ")).toContain("Join ops");
    await pick(saved, "Join ops");
    await waitFor(() => expect(valueOf(one("sio-event")!)).toBe("join"));
    expect(valueOf(one("sio-args")!)).toBe('["ops"]');
    expect(switchOn(one("sio-ack")!)).toBe(true);

    await pick(
      await find("composer-saved"),
      tr("en", "realtime-composer-save"),
    );
    const sheet = await waitFor(() => {
      const d = document.querySelector<HTMLElement>('[role="dialog"]');
      if (!d) throw new Error("no name sheet");
      return d;
    });
    const name = sheet.querySelector("input") as HTMLInputElement;
    await fireEvent.input(name, { target: { value: "greet" } });
    await fireEvent.keyDown(name, { key: "Enter" });
    await waitFor(() => expect(editsOf("Socketio")).toHaveLength(1));
    const messages = lastSio().messages;
    expect(messages).toHaveLength(2);
    expect(messages[0]).toEqual(JOIN_OPS);
    expect(messages[1]).toEqual({
      name: "greet",
      event: "join",
      args: '["ops"]',
      ack: true,
    });
  });

  it("ac20_f_path_edits_the_socketio_spec_and_has_the_default_placeholder", async () => {
    await bootDialects();
    await openRequest(S.sio, true);
    const path = await find("sio-path");
    expect(inputIn(path).getAttribute("placeholder")).toBe("/socket.io/");
    await commitText(path, "/rt/");
    await waitFor(() => expect(lastSio()?.path).toBe("/rt/"));
    expect(one("connection-ping")).toBeNull();
  });

  it("ac20_f_namespace_and_sid_come_from_the_open_row", async () => {
    await bootDialects();
    const tab = await connectSio();
    const ns = await find("sio-namespace");
    expect(text(ns) || inputIn(ns).value).toBe("/");
    const field = ns.querySelector(
      "input, textarea",
    ) as HTMLInputElement | null;
    if (field) expect(field.readOnly || field.disabled).toBe(true);
    else expect(ns.getAttribute("contenteditable")).not.toBe("true");
    await emitAll(tab, [
      openEvent(),
      dialectMessage(1, "info", "open", "s-1", { event: "/admin" }),
    ]);
    await waitFor(() => {
      const el = one("sio-namespace")!;
      const input = el.querySelector("input") as HTMLInputElement | null;
      expect(input ? input.value : text(el)).toBe("/admin");
    });
    expect(one("sio-namespace")!.getAttribute("title")).toBe("/admin");
    await waitFor(() => {
      const el = one("sio-sid")!;
      const input = el.querySelector("input") as HTMLInputElement | null;
      expect(input ? input.value : text(el)).toContain("s-1");
    });
  });

  it("ac20_f_auth_and_reconnect_edit_the_socketio_spec", async () => {
    await bootDialects();
    await openRequest(S.sio, true);
    const auth = '{ "token": "{{other}}" }';
    await commitText(await find("sio-auth"), auth);
    await waitFor(() => expect(lastSio()?.auth).toBe(auth));
    const reconnect = await find("connection-reconnect");
    const n = editsOf("Socketio").length;
    await fireEvent.click(
      reconnect.querySelector("input, [role='switch']") ?? reconnect,
    );
    await waitFor(() => expect(editsOf("Socketio").length).toBeGreaterThan(n));
    expect(lastSio().reconnect).toBe(false);
  });

  it("ac20_g_rows_show_event_and_ack_chips_and_the_open_line", async () => {
    await bootDialects();
    await sioLive();
    await waitFor(() => expect(logRowEls()).toHaveLength(4));
    const rows = logRowEls();
    expect(text(rows[0])).toContain(
      tr("en", "realtime-log-sio-open", { namespace: "/admin", sid: "s-1" }),
    );
    const notify = rows[3].querySelector('[data-testid="message-log-event"]');
    expect(text(notify)).toBe("notify");
    expect(notify!.getAttribute("title")).toBe("notify");
    const ack = rows[2].querySelector('[data-testid="message-log-ack"]');
    expect(text(ack)).toBe(tr("en", "realtime-log-ack", { id: 1 }));
    expect(text(rows[2])).toContain('["ok","ops"]');
    expect(text(rows[3])).toContain('[{"room":"ops","n":1}]');
  });

  it("ac20_g_ack_timeout_row_shows_the_fluent_text", async () => {
    await bootDialects();
    await sioLive([
      dialectMessage(5, "info", "ack", "", {
        ack_id: 2,
        event: "sio.ack_timeout",
      }),
    ]);
    await waitFor(() =>
      expect(logRowEls().map(text).join(" | ")).toContain(
        tr("en", "sio-ack_timeout", { id: "2" }),
      ),
    );
  });

  it("ac20_h_listener_chips_filter_the_log_and_add_a_listener", async () => {
    await bootDialects();
    await sioLive();
    await waitFor(() => expect(logRowEls()).toHaveLength(4));
    const chips = byTestId("sio-listener").map(text);
    expect(chips).toContain("notify");
    expect(chips).toContain("join");

    await fireEvent.click(listenerChip("notify"));
    await waitFor(() =>
      expect(listenerChip("notify").getAttribute("aria-pressed")).toBe("true"),
    );
    await waitFor(() => expect(logRowEls()).toHaveLength(1));
    expect(
      text(logRowEls()[0].querySelector('[data-testid="message-log-event"]')),
    ).toBe("notify");
    await fireEvent.click(listenerChip("notify"));
    await waitFor(() =>
      expect(listenerChip("notify").getAttribute("aria-pressed")).not.toBe(
        "true",
      ),
    );
    await waitFor(() => expect(logRowEls()).toHaveLength(4));

    const add = inputIn(await find("sio-listener-add"));
    add.focus();
    await fireEvent.input(add, { target: { value: "typing" } });
    await fireEvent.keyDown(add, { key: "Enter" });
    await waitFor(() =>
      expect(lastSio()?.listeners).toEqual(["notify", "presence", "typing"]),
    );
  });

  it("ac20_i_status_is_connecting_until_open_then_live", async () => {
    await bootDialects();
    const tab = await connectSio();
    await waitFor(() =>
      expect(status()).toBe(tr("en", "realtime-status-connecting")),
    );
    await emitAll(tab, [openEvent()]);
    await waitFor(() =>
      expect(status()).toBe(tr("en", "realtime-status-live")),
    );
  });
});
