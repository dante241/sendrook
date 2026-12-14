// The Realtime editor of `Sensors` (Fixture GUI `realtime-mqtt`): the MQTT segment, the topic / QoS /
// retain / payload composer and `session_publish`, its error line, saved publishes, the Subscriptions
// list with `session_subscribe` / `session_unsubscribe`, the MQTT connection card, topic / QoS / retain /
// packet-id chips in the log, the warning rows, and the status pill.
//
// | Clause      | Tests |
// | AC-24.a–j   | ac24_* |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { errorInfo, press } from "../harness";
import {
  byTestId,
  callCount,
  control,
  emitAll,
  find,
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
  LED_ON,
  M,
  P,
  bootMqttSoap,
  chooseQos,
  choices,
  connectSensors,
  editsOf,
  inputIn,
  mqttMessage,
  openEvent,
  qosOf,
  sensorsLive,
  setSwitch,
  shownLabel,
  switchIn,
  switchOn,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const status = () => text(one("realtime-status"));

/** The last `RequestEdit::Mqtt` value sent. */
const lastMqtt = (): Json => editsOf("Mqtt").at(-1);

const PUBLISH = {
  topic: "sensors/led",
  payload: { format: "text", text: "on" },
  qos: 1,
  retain: true,
};

/** Commits a text field: `setText`, then `blur` on its input (or its CodeMirror content). */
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

/** Fills the composer: topic, QoS, retain and payload. */
async function compose(
  topic: string,
  qos: 0 | 1 | 2,
  retain: boolean,
  payload: string,
) {
  await setText(await find("mqtt-topic"), topic);
  await chooseQos(await find("mqtt-qos"), qos);
  await setSwitch(await find("mqtt-retain"), retain);
  await setText(await find("composer-text"), payload);
}

function subscriptionRow(filter: string): HTMLElement | undefined {
  return byTestId("mqtt-subscription").find(
    (el) => el.getAttribute("title") === filter || text(el).includes(filter),
  );
}

describe("AC-24 RealtimeEditor for MQTT", () => {
  it("ac24_a_mqtt_segment_is_enabled", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    const seg = await find("realtime-kind");
    expect(
      control(seg, tr("en", "realtime-kind-mqtt")).getAttribute(
        "aria-disabled",
      ),
    ).not.toBe("true");
  });

  it("ac24_a_choosing_mqtt_on_a_websocket_request_edits_the_kind", async () => {
    await bootMqttSoap();
    await openRequest(P.chat, true);
    const seg = await find("realtime-kind");
    await pick(seg, tr("en", "realtime-kind-mqtt"));
    await waitFor(() => expect(editsOf("Kind")).toEqual(["mqtt"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.chat,
      edit: { Kind: "mqtt" },
    });
  });

  it("ac24_b_composer_has_topic_qos_retain_and_format_without_sio_event", async () => {
    await bootMqttSoap();
    await sensorsLive();
    await find("mqtt-topic");
    const qos = await find("mqtt-qos");
    expect(choices(qos)).toHaveLength(3);
    const retain = await find("mqtt-retain");
    expect(switchIn(retain).getAttribute("role")).toBe("switch");
    await find("composer-format");
    expect(one("sio-event")).toBeNull();
  });

  it("ac24_c_publish_button_sends_session_publish", async () => {
    await bootMqttSoap();
    const tab = await sensorsLive();
    await compose("sensors/led", 1, true, "on");
    const send = await find("composer-send");
    // The label, then the shortcut as plain text when Send has one (the artboard's `Send ⌘↵`).
    expect(text(send).startsWith(tr("en", "mqtt-publish"))).toBe(true);
    await fireEvent.click(send);
    await waitFor(() => expect(lastCall("session_publish")).toBeDefined());
    expect(lastCall("session_publish")).toEqual({
      tabId: tab,
      publish: PUBLISH,
    });
  });

  it("ac24_c_mod_enter_in_the_payload_publishes", async () => {
    await bootMqttSoap();
    const tab = await sensorsLive();
    await compose("sensors/led", 1, true, "on");
    const payload = await find("composer-text");
    const target =
      payload.querySelector<HTMLElement>(".cm-content, input, textarea") ??
      payload;
    target.focus();
    press("Enter", { mod: true }, target);
    await waitFor(() => expect(lastCall("session_publish")).toBeDefined());
    expect(lastCall("session_publish")).toEqual({
      tabId: tab,
      publish: PUBLISH,
    });
  });

  it("ac24_d_saved_publishes_fill_the_composer_and_save_adds_one", async () => {
    await bootMqttSoap();
    await sensorsLive();
    const saved = await find("composer-saved");
    expect(
      (saved.querySelector("select") ? choices(saved) : [text(saved)]).join(
        " | ",
      ),
    ).toContain("LED on");
    await setText(await find("mqtt-topic"), "other/topic");
    await pick(saved, "LED on");
    await waitFor(() =>
      expect(valueOf(one("mqtt-topic")!)).toBe("sensors/led"),
    );
    expect(valueOf(one("composer-text")!)).toBe("on");
    expect(qosOf(one("mqtt-qos")!)).toBe("1");
    expect(switchOn(one("mqtt-retain")!)).toBe(true);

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
    await fireEvent.input(name, { target: { value: "LED again" } });
    await fireEvent.keyDown(name, { key: "Enter" });
    await waitFor(() => expect(editsOf("Mqtt")).toHaveLength(1));
    const messages = lastMqtt().messages;
    expect(messages).toHaveLength(2);
    expect(messages[0]).toMatchObject(LED_ON);
    expect(messages[1]).toMatchObject({
      name: "LED again",
      topic: "sensors/led",
      payload: "on",
      qos: 1,
      retain: true,
    });
  });

  it("ac24_e_subscriptions_list_shows_the_filter_with_its_qos", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    const list = await find("mqtt-subscriptions");
    const row = await waitFor(() => {
      const r = subscriptionRow("sensors/#");
      if (!r) throw new Error("no sensors/# subscription");
      return r;
    });
    expect(list.contains(row)).toBe(true);
    expect(row.getAttribute("title")).toBe("sensors/#");
    expect(
      text(row.querySelector('[data-testid="mqtt-subscription-qos"]')),
    ).toContain("1");
  });

  it("ac24_e_subscribe_adds_the_filter_and_subscribes_when_live", async () => {
    await bootMqttSoap();
    const tab = await sensorsLive();
    await setText(await find("mqtt-filter-input"), "alerts/+");
    await chooseQos(await find("mqtt-filter-qos"), 2);
    await fireEvent.click(await find("mqtt-subscribe"));
    await waitFor(() =>
      expect(lastMqtt()?.subscriptions).toEqual([
        { filter: "sensors/#", qos: 1 },
        { filter: "alerts/+", qos: 2 },
      ]),
    );
    await waitFor(() => expect(lastCall("session_subscribe")).toBeDefined());
    expect(lastCall("session_subscribe")).toEqual({
      tabId: tab,
      subscribe: { filter: "alerts/+", qos: 2 },
    });
  });

  it("ac24_f_remove_drops_the_filter_and_unsubscribes_when_live", async () => {
    await bootMqttSoap();
    const tab = await sensorsLive();
    const row = await waitFor(() => {
      const r = subscriptionRow("sensors/#");
      if (!r) throw new Error("no sensors/# subscription");
      return r;
    });
    await fireEvent.click(await find("mqtt-subscription-remove", row));
    await waitFor(() => expect(lastMqtt()?.subscriptions ?? []).toEqual([]));
    await waitFor(() => expect(lastCall("session_unsubscribe")).toBeDefined());
    expect(lastCall("session_unsubscribe")).toEqual({
      tabId: tab,
      filter: "sensors/#",
    });
  });

  it("ac24_f_remove_when_not_connected_calls_no_session_command", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    const row = await waitFor(() => {
      const r = subscriptionRow("sensors/#");
      if (!r) throw new Error("no sensors/# subscription");
      return r;
    });
    await fireEvent.click(await find("mqtt-subscription-remove", row));
    await waitFor(() => expect(lastMqtt()?.subscriptions ?? []).toEqual([]));
    await settle(50);
    for (const cmd of [
      "session_unsubscribe",
      "session_subscribe",
      "session_publish",
    ])
      expect(callCount(cmd), cmd).toBe(0);
  });

  it("ac24_g_version_pop_up_offers_mqtt_5_and_3_1_1_and_edits_the_spec", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    const version = await find("mqtt-version");
    expect(choices(version)).toEqual([
      tr("en", "mqtt-version-5"),
      tr("en", "mqtt-version-311"),
    ]);
    expect(shownLabel(version)).toBe(tr("en", "mqtt-version-5"));
    await pick(version, tr("en", "mqtt-version-311"));
    await waitFor(() => expect(lastMqtt()?.version).toBe("v311"));
    expect(one("connection-ping")).toBeNull();
  });

  it("ac24_g_client_id_keep_alive_and_will_fields_edit_the_spec", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    await commitText(await find("mqtt-client-id"), "dev-2");
    await waitFor(() => expect(lastMqtt()?.client_id).toBe("dev-2"));
    await commitText(await find("mqtt-keep-alive"), "30");
    await waitFor(() => expect(lastMqtt()?.keep_alive_s).toBe(30));
    await commitText(await find("mqtt-will-topic"), "devices/x/status");
    await waitFor(() =>
      expect(lastMqtt()?.will?.topic).toBe("devices/x/status"),
    );
    await commitText(await find("mqtt-will-payload"), "gone");
    await waitFor(() => expect(lastMqtt()?.will?.payload).toBe("gone"));
    await chooseQos(await find("mqtt-will-qos"), 2);
    await waitFor(() => expect(lastMqtt()?.will?.qos).toBe(2));
  });

  it("ac24_g_switches_edit_clean_start_will_retain_and_reconnect", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    const clean = await find("mqtt-clean-start");
    expect(switchOn(clean)).toBe(true);
    await setSwitch(clean, false);
    await waitFor(() => expect(lastMqtt()?.clean_start).toBe(false));

    const willRetain = await find("mqtt-will-retain");
    expect(switchOn(willRetain)).toBe(true);
    await setSwitch(willRetain, false);
    await waitFor(() => expect(lastMqtt()?.will?.retain).toBe(false));

    const reconnect = await find("connection-reconnect");
    const n = editsOf("Mqtt").length;
    await fireEvent.click(
      reconnect.querySelector("input, [role='switch']") ?? reconnect,
    );
    await waitFor(() => expect(editsOf("Mqtt").length).toBeGreaterThan(n));
    expect(lastMqtt().reconnect).toBe(false);
  });

  it("ac24_h_publish_rows_show_topic_qos_retain_and_packet_id_chips", async () => {
    await bootMqttSoap();
    await sensorsLive();
    await waitFor(() => expect(logRowEls().length).toBeGreaterThanOrEqual(7));
    const rows = logRowEls();
    const temp = rows.find((r) => text(r).includes("21.5"))!;
    expect(temp, rows.map(text).join(" | ")).toBeDefined();
    const topic = temp.querySelector('[data-testid="message-log-topic"]');
    expect(text(topic)).toBe("sensors/temp");
    expect(topic!.getAttribute("title")).toBe("sensors/temp");
    expect(text(temp.querySelector('[data-testid="message-log-qos"]'))).toBe(
      tr("en", "realtime-log-qos", { qos: 1 }),
    );
    expect(text(temp.querySelector('[data-testid="message-log-retain"]'))).toBe(
      tr("en", "realtime-log-retain"),
    );
    const led = rows.find(
      (r) =>
        text(r.querySelector('[data-testid="message-log-topic"]')) ===
        "sensors/led",
    )!;
    expect(led).toBeDefined();
    expect(
      text(led.querySelector('[data-testid="message-log-packet-id"]')),
    ).toBe(tr("en", "realtime-log-packet-id", { id: 2 }));
  });

  it("ac24_h_version_fallback_and_publish_lost_rows_show_the_fluent_text", async () => {
    await bootMqttSoap();
    await sensorsLive([
      mqttMessage(8, "info", "text", "3.1.1", {
        event: "mqtt.version_fallback",
      }),
      mqttMessage(9, "info", "ack", "", {
        event: "mqtt.publish_lost",
        packet_id: 3,
      }),
    ]);
    await waitFor(() => {
      const all = logRowEls().map(text).join(" | ");
      expect(all).toContain(tr("en", "mqtt-version_fallback"));
      expect(all).toContain(tr("en", "mqtt-publish_lost", { packet_id: "3" }));
    });
  });

  it("ac24_i_status_is_connecting_until_open_then_live", async () => {
    await bootMqttSoap();
    const tab = await connectSensors();
    await waitFor(() =>
      expect(status()).toBe(tr("en", "realtime-status-connecting")),
    );
    await emitAll(tab, [openEvent()]);
    await waitFor(() =>
      expect(status()).toBe(tr("en", "realtime-status-live")),
    );
  });

  it("ac24_j_topic_invalid_shows_the_fluent_text_and_the_ui_does_not_check_topics", async () => {
    await bootMqttSoap({
      handlers: {
        session_publish: () => {
          throw errorInfo("mqtt.topic_invalid", { topic: "sensors/#" });
        },
      },
    });
    const tab = await sensorsLive();
    await compose("sensors/#", 0, false, "x");
    await fireEvent.click(await find("composer-send"));
    await waitFor(() => expect(lastCall("session_publish")).toBeDefined());
    expect(lastCall("session_publish")).toEqual({
      tabId: tab,
      publish: {
        topic: "sensors/#",
        payload: { format: "text", text: "x" },
        qos: 0,
        retain: false,
      },
    });
    const err = await find("mqtt-error");
    await waitFor(() =>
      expect(text(err)).toContain(
        tr("en", "mqtt-topic_invalid", { topic: "sensors/#" }),
      ),
    );
    expect(inputIn(await find("mqtt-topic")).value).toBe("sensors/#");
  });
});
