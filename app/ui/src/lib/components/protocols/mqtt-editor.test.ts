// The request pane of an MQTT request: the kind switch, the composer (topic, QoS, Retain, payload,
// Publish, saved publishes), the Subscriptions list, the Connection card (version, client ID, clean
// start, keep-alive, last will, reconnect), the log's MQTT chips and notices, the status pill and the
// refused publish.
//
// Clause → test:
//   AC-24.a kind switch                ac24_a_*
//   AC-24.b composer fields            ac24_b_*
//   AC-24.c Publish / Mod+Enter        ac24_c_*
//   AC-24.d saved publishes            ac24_d_*
//   AC-24.e subscribe                  ac24_e_*
//   AC-24.f unsubscribe                ac24_f_*
//   AC-24.g Connection card            ac24_g_*
//   AC-24.h log rows                   ac24_h_*
//   AC-24.i status pill                ac24_i_*
//   AC-24.j refused publish            ac24_j_*
//   AC-25.e kit controls               ac25_e_*
//   AC-27.b long topics carry a title  ac27_b_*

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
  type Json,
} from "../../../../tests/acceptance/harness";
import { executeCommand } from "../../commands";
import { setLang, t, tCode } from "../../i18n";
import { tabs } from "../../stores/tabs";

const id = (s: string) => `01HXMQTT${s}`.padEnd(26, "0");
const PROTOCOLS = id("C1");
const SENSORS = id("R1");
const CHAT = id("R2");

const LED_ON = {
  name: "LED on",
  topic: "sensors/led",
  payload: "on",
  qos: 1,
  retain: true,
};
const WILL = { topic: "sensors/status", payload: "offline" };
const LONG_TOPIC = `sensors/${"t".repeat(112)}`;

function requests(
  subscriptions: Json[] = [{ filter: "sensors/#", qos: 1 }],
): Record<string, Json> {
  return {
    [SENSORS]: request(SENSORS, "Sensors", "GET", "mqtt://broker.test:1883", {
      kind: "mqtt",
      mqtt: { subscriptions, messages: [LED_ON], will: WILL },
    }),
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

function tree(reqs: Record<string, Json>): Json {
  return {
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
        children: [SENSORS, CHAT].map((k) => leaf(reqs[k])),
      },
    ],
  };
}

async function boot(
  handlers: Record<string, (a: Json) => unknown> = {},
  reqs: Record<string, Json> = requests(),
) {
  const TREE = tree(reqs);
  await bootWorkspace({
    requests: reqs,
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      session_open: () => null,
      session_close: () => null,
      session_publish: () => null,
      session_subscribe: () => null,
      session_unsubscribe: () => null,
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
      document.querySelector(`[data-testid="tree-row"][data-id="${SENSORS}"]`),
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
  const el = Array.from(group.querySelectorAll<HTMLElement>("button")).find(
    (b) => textOf(b) === label,
  );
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

/** The native select of the pop-up `testid`. */
function selectOf(testid: string): HTMLSelectElement {
  const el = one(testid);
  const select =
    el instanceof HTMLSelectElement ? el : el?.querySelector("select");
  if (!select) throw new Error(`no ${testid} select`);
  return select;
}

async function choose(testid: string, value: string) {
  const select = selectOf(testid);
  select.value = value;
  await fireEvent.change(select, { target: { value } });
}

async function chooseLabel(testid: string, label: string) {
  const o = Array.from(selectOf(testid).options).find(
    (x) => textOf(x) === label,
  );
  if (!o) throw new Error(`${testid} has no option ${label}`);
  await choose(testid, o.value);
}

async function setField(testid: string, value: string) {
  const el = inputOf(testid);
  el.focus();
  await fireEvent.input(el, { target: { value } });
  await fireEvent.change(el, { target: { value } });
}

const mqttEdits = (): Json[] =>
  (calls("request_edit") as Json[]).filter(
    (a) => arg(a, "id") === SENSORS && a.edit && "Mqtt" in a.edit,
  );
const lastMqtt = () => mqttEdits().at(-1)!.edit.Mqtt;

const at = (n: number) =>
  new Date(2026, 11, 15, 9, 30, 0, 0).getTime() * 1000 + n * 1000;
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
    status: 0,
    reason: "success",
    headers: [],
    timing: timing(),
    tls: null,
    subprotocol: "mqtt/5",
    warnings: [],
  };
}

const emit = (tab: string, event: Json) => emitEvent(`session://${tab}`, event);

/** Connects the shown request and lets the engine report `open`. */
async function goLive(el: HTMLElement): Promise<string> {
  const tab = activeTab();
  await fireEvent.click(await find("realtime-connect", el));
  await waitFor(() => expect(callCount("session_open")).toBe(1));
  await emit(tab, { type: "open", handshake: handshake() });
  await waitFor(() =>
    expect(textOf(one("realtime-status", el))).toContain(
      t("realtime-status-live"),
    ),
  );
  return tab;
}

/** Fills the composer with `sensors/led`, QoS 1, Retain on and the payload `on`. */
async function fillLedOn() {
  await setField("mqtt-topic", "sensors/led");
  await choose("mqtt-qos", "1");
  await fireEvent.click(inputOf("mqtt-retain"));
  await setField("composer-text", "on");
}

const PUBLISHED = {
  topic: "sensors/led",
  payload: { format: "text", text: "on" },
  qos: 1,
  retain: true,
};

beforeEach(() => setLang("en"));
afterEach(() => {
  cleanup();
  setLang("en");
});

describe("kind switch", () => {
  it("ac24_a_mqtt_is_enabled_and_choosing_it_on_a_websocket_request_edits_the_kind", async () => {
    await boot();
    await editorOf(CHAT);
    const mqtt = await option("realtime-kind", t("realtime-kind-mqtt"));
    expect(mqtt.getAttribute("aria-disabled")).not.toBe("true");
    await fireEvent.click(mqtt);
    await waitFor(() =>
      expect(
        (calls("request_edit") as Json[]).filter(
          (a) => a.edit && "Kind" in a.edit,
        ),
      ).toEqual([
        expect.objectContaining({ id: CHAT, edit: { Kind: "mqtt" } }),
      ]),
    );
  });

  it("ac24_a_an_mqtt_request_shows_mqtt_pressed", async () => {
    await boot();
    await editorOf(SENSORS);
    const mqtt = await option("realtime-kind", t("realtime-kind-mqtt"));
    await waitFor(() => expect(mqtt.getAttribute("aria-pressed")).toBe("true"));
  });
});

describe("composer", () => {
  it("ac24_b_the_mqtt_composer_has_topic_qos_retain_and_format_and_no_event", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    await find("mqtt-topic", el);
    expect(
      Array.from(selectOf("mqtt-qos").options).map((o) => textOf(o)),
    ).toEqual([t("mqtt-qos-0"), t("mqtt-qos-1"), t("mqtt-qos-2")]);
    expect(inputOf("mqtt-retain").getAttribute("role")).toBe("switch");
    expect(one("composer-format", el)).not.toBeNull();
    expect(one("composer-text", el)).not.toBeNull();
    expect(one("sio-event", el)).toBeNull();
    expect(textOf(one("composer-send", el))).toContain(t("mqtt-publish"));
  });

  it("ac24_c_publish_sends_topic_payload_qos_and_retain", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    const tab = await goLive(el);
    await fillLedOn();
    await fireEvent.click(await find("composer-send", el));
    await waitFor(() => expect(callCount("session_publish")).toBe(1));
    expect(lastCall("session_publish")).toEqual({
      tabId: tab,
      publish: PUBLISHED,
    });
  });

  it("ac24_c_mod_enter_in_the_payload_publishes", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    const tab = await goLive(el);
    await fillLedOn();
    press("Enter", { mod: true }, inputOf("composer-text"));
    await waitFor(() => expect(callCount("session_publish")).toBe(1));
    expect(lastCall("session_publish")).toEqual({
      tabId: tab,
      publish: PUBLISHED,
    });
  });

  it("ac24_d_a_saved_publish_fills_the_composer_and_save_current_adds_one", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    await find("mqtt-topic", el);
    await chooseLabel("composer-saved", "LED on");
    await waitFor(() =>
      expect(inputOf("mqtt-topic").value).toBe("sensors/led"),
    );
    expect(inputOf("composer-text").value).toBe("on");
    expect(selectOf("mqtt-qos").value).toBe("1");
    expect((inputOf("mqtt-retain") as HTMLInputElement).checked).toBe(true);

    await setField("composer-text", "off");
    await chooseLabel("composer-saved", t("realtime-composer-save"));
    const name = await waitFor(() => {
      const field = document.querySelector<HTMLInputElement>(
        '[role="dialog"] input, dialog input',
      );
      if (!field) throw new Error("no name sheet");
      return field;
    });
    await fireEvent.input(name, { target: { value: "LED off" } });
    await fireEvent.keyDown(name, { key: "Enter" });
    await waitFor(() => expect(mqttEdits()).toHaveLength(1));
    expect(lastMqtt().messages).toEqual([
      LED_ON,
      {
        name: "LED off",
        topic: "sensors/led",
        payload: "off",
        format: "text",
        qos: 1,
        retain: true,
      },
    ]);
    expect(lastMqtt().subscriptions).toEqual([{ filter: "sensors/#", qos: 1 }]);
  });

  it("ac24_j_a_refused_publish_shows_the_translated_error_and_the_ui_does_not_check_the_topic", async () => {
    await boot({
      session_publish: () => {
        throw errorInfo("mqtt.topic_invalid", { topic: "sensors/#" });
      },
    });
    const el = await editorOf(SENSORS);
    await goLive(el);
    // A wildcard is not a topic to publish to: the composer sends it as typed, the engine refuses it.
    await setField("mqtt-topic", "sensors/#");
    await setField("composer-text", "on");
    await fireEvent.click(await find("composer-send", el));
    await waitFor(() => expect(callCount("session_publish")).toBe(1));
    expect(lastCall("session_publish").publish.topic).toBe("sensors/#");
    const error = await find("mqtt-error", el);
    expect(textOf(error)).toBe(
      tCode("mqtt.topic_invalid", { topic: "sensors/#" }),
    );
    expect(textOf(error)).not.toBe("mqtt-topic_invalid");
  });
});

describe("subscriptions", () => {
  it("ac24_e_lists_filters_and_subscribe_edits_the_spec_and_subscribes_when_live", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    const list = await find("mqtt-subscriptions", el);
    const sub = all("mqtt-subscription", list);
    expect(sub).toHaveLength(1);
    expect(sub[0].getAttribute("title")).toBe("sensors/#");
    expect(textOf(sub[0])).toContain("sensors/#");
    expect(textOf(one("mqtt-subscription-qos", sub[0]))).toBe(
      t("realtime-log-qos", { qos: 1 }),
    );

    // Not connected: only the request changes.
    await setField("mqtt-filter-input", "alerts/+");
    await choose("mqtt-filter-qos", "2");
    await fireEvent.click(await find("mqtt-subscribe", el));
    await waitFor(() => expect(mqttEdits()).toHaveLength(1));
    expect(lastMqtt().subscriptions).toEqual([
      { filter: "sensors/#", qos: 1 },
      { filter: "alerts/+", qos: 2 },
    ]);
    expect(lastMqtt().messages).toEqual([LED_ON]);
    await settle(30);
    expect(callCount("session_subscribe")).toBe(0);

    const tab = await goLive(el);
    await setField("mqtt-filter-input", "alerts/+");
    await choose("mqtt-filter-qos", "2");
    await fireEvent.click(await find("mqtt-subscribe", el));
    await waitFor(() => expect(callCount("session_subscribe")).toBe(1));
    expect(lastCall("session_subscribe")).toEqual({
      tabId: tab,
      subscribe: { filter: "alerts/+", qos: 2 },
    });
    expect(mqttEdits()).toHaveLength(2);
  });

  it("ac24_f_remove_edits_the_spec_and_unsubscribes_only_when_live", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    await find("mqtt-subscriptions", el);
    await fireEvent.click(await find("mqtt-subscription-remove", el));
    await waitFor(() => expect(mqttEdits()).toHaveLength(1));
    expect(lastMqtt().subscriptions).toEqual([]);
    await settle(30);
    expect(callCount("session_unsubscribe")).toBe(0);
    expect(callCount("session_subscribe")).toBe(0);

    const tab = await goLive(el);
    await fireEvent.click(await find("mqtt-subscription-remove", el));
    await waitFor(() => expect(callCount("session_unsubscribe")).toBe(1));
    expect(lastCall("session_unsubscribe")).toEqual({
      tabId: tab,
      filter: "sensors/#",
    });
  });
});

describe("connection card", () => {
  it("ac24_g_every_mqtt_field_edits_the_spec_and_there_is_no_ping", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    const card = await find("connection-card", el);
    expect(one("connection-ping", card)).toBeNull();

    expect(
      Array.from(selectOf("mqtt-version").options).map((o) => textOf(o)),
    ).toEqual([t("mqtt-version-5"), t("mqtt-version-311")]);
    await chooseLabel("mqtt-version", t("mqtt-version-311"));
    await waitFor(() => expect(mqttEdits()).toHaveLength(1));
    expect(lastMqtt().version).toBe("v311");

    await setField("mqtt-client-id", "sensor-{{deviceId}}");
    await waitFor(() => expect(mqttEdits()).toHaveLength(2));
    expect(lastMqtt().client_id).toBe("sensor-{{deviceId}}");

    const clean = inputOf("mqtt-clean-start") as HTMLInputElement;
    expect(clean.getAttribute("role")).toBe("switch");
    expect(clean.checked).toBe(true);
    await fireEvent.click(clean);
    await waitFor(() => expect(mqttEdits()).toHaveLength(3));
    expect(lastMqtt().clean_start).toBe(false);

    await setField("mqtt-keep-alive", "30");
    await waitFor(() => expect(mqttEdits()).toHaveLength(4));
    expect(lastMqtt().keep_alive_s).toBe(30);

    expect(inputOf("mqtt-will-topic").value).toBe(WILL.topic);
    await setField("mqtt-will-topic", "sensors/gone");
    await waitFor(() => expect(mqttEdits()).toHaveLength(5));
    expect(lastMqtt().will).toEqual({ ...WILL, topic: "sensors/gone" });

    await setField("mqtt-will-payload", "bye");
    await waitFor(() => expect(mqttEdits()).toHaveLength(6));
    expect(lastMqtt().will).toEqual({ ...WILL, payload: "bye" });

    await choose("mqtt-will-qos", "1");
    await waitFor(() => expect(mqttEdits()).toHaveLength(7));
    expect(lastMqtt().will).toEqual({ ...WILL, qos: 1 });

    await fireEvent.click(inputOf("mqtt-will-retain"));
    await waitFor(() => expect(mqttEdits()).toHaveLength(8));
    expect(lastMqtt().will).toEqual({ ...WILL, retain: true });

    const reconnect = inputOf("connection-reconnect") as HTMLInputElement;
    expect(reconnect.checked).toBe(true);
    await fireEvent.click(reconnect);
    await waitFor(() => expect(mqttEdits()).toHaveLength(9));
    expect(lastMqtt().reconnect).toBe(false);
    expect(lastMqtt().subscriptions).toEqual([{ filter: "sensors/#", qos: 1 }]);
  });
});

describe("log", () => {
  it("ac24_h_publish_row_chips_and_mqtt_notices_read_through_their_keys", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    const tab = await goLive(el);
    await emit(
      tab,
      row(1, "received", "text", "21.5", {
        event: "PUBLISH",
        topic: "sensors/temp",
        qos: 1,
        retain: true,
        packet_id: 7,
      }),
    );
    await emit(
      tab,
      row(2, "info", "text", "3.1.1", { event: "mqtt.version_fallback" }),
    );
    await emit(
      tab,
      row(3, "info", "ack", "", { event: "mqtt.publish_lost", packet_id: 9 }),
    );
    await waitFor(() => expect(all("message-log-row", el)).toHaveLength(3));
    const rows = all("message-log-row", el);
    const topic = one("message-log-topic", rows[0]);
    expect(textOf(topic)).toBe("sensors/temp");
    expect(topic?.getAttribute("title")).toBe("sensors/temp");
    expect(textOf(one("message-log-qos", rows[0]))).toBe("QoS 1");
    expect(textOf(one("message-log-qos", rows[0]))).toBe(
      t("realtime-log-qos", { qos: 1 }),
    );
    expect(textOf(one("message-log-retain", rows[0]))).toBe(
      t("realtime-log-retain"),
    );
    expect(textOf(one("message-log-packet-id", rows[0]))).toBe(
      t("realtime-log-packet-id", { id: "7" }),
    );
    expect(textOf(one("message-log-event", rows[0]))).toBe("PUBLISH");
    expect(textOf(rows[0])).toContain("21.5");
    expect(textOf(rows[1])).toContain(tCode("mqtt.version_fallback"));
    expect(textOf(rows[1])).not.toContain("mqtt.version_fallback");
    expect(textOf(rows[2])).toContain(
      tCode("mqtt.publish_lost", { packet_id: "9" }),
    );
    expect(textOf(rows[2])).not.toContain("mqtt.publish_lost");
  });

  it("ac24_h_a_qos_0_row_without_retain_shows_no_retained_mark_or_packet_id", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    const tab = await goLive(el);
    await emit(
      tab,
      row(1, "received", "text", "on", {
        event: "PUBLISH",
        topic: "sensors/led",
        qos: 0,
        retain: false,
      }),
    );
    const r = await find("message-log-row", el);
    expect(textOf(one("message-log-qos", r))).toBe(
      t("realtime-log-qos", { qos: 0 }),
    );
    expect(one("message-log-retain", r)).toBeNull();
    expect(one("message-log-packet-id", r)).toBeNull();
  });
});

describe("status", () => {
  it("ac24_i_connecting_after_session_open_until_open_then_live", async () => {
    await boot();
    const el = await editorOf(SENSORS);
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

describe("controls and layout", () => {
  it("ac25_e_the_mqtt_switches_are_kit_switches", async () => {
    await boot();
    const el = await editorOf(SENSORS);
    await find("mqtt-topic", el);
    for (const testid of [
      "mqtt-retain",
      "mqtt-clean-start",
      "mqtt-will-retain",
      "connection-reconnect",
    ]) {
      const input = inputOf(testid);
      expect(input.getAttribute("role"), testid).toBe("switch");
      expect(input.getAttribute("type"), testid).toBe("checkbox");
    }
    // No bespoke toggle buttons in the MQTT parts of the pane.
    for (const testid of [
      "composer",
      "mqtt-subscriptions",
      "connection-card",
    ]) {
      const part = one(testid, el)!;
      const bespoke = Array.from(
        part.querySelectorAll("[aria-pressed]"),
      ).filter((b) => !b.closest('[role="group"]'));
      expect(bespoke, testid).toEqual([]);
    }
  });

  it("ac27_b_a_120_character_topic_carries_its_full_name_as_title", async () => {
    expect(LONG_TOPIC).toHaveLength(120);
    await boot({}, requests([{ filter: LONG_TOPIC, qos: 0 }]));
    const el = await editorOf(SENSORS);
    const sub = await find("mqtt-subscription", el);
    expect(sub.getAttribute("title")).toBe(LONG_TOPIC);
    const tab = await goLive(el);
    await emit(
      tab,
      row(1, "received", "text", "1", {
        event: "PUBLISH",
        topic: LONG_TOPIC,
        qos: 0,
      }),
    );
    const chip = await find("message-log-topic", el);
    expect(chip.getAttribute("title")).toBe(LONG_TOPIC);
  });
});
