// i18n and style guards of the MQTT / SOAP strings: every Fluent key of the contract in en and vi, every
// new code translated, the MQTT and SOAP labels in vi with user data kept, the colour pairs in the
// contrast matrix, the hard-coded-style guard and kit switches, and the vi sweep of the `realtime-mqtt-vi`
// and `soap-vi` screens: no text node is left in English.
//
// | Clause  | Tests |
// | AC-25.a | ac25_a_* (`cargo test -p sendrook-i18n` runs in the gate) |
// | AC-25.b | ac25_b_* |
// | AC-25.c | ac25_c_* |
// | AC-25.d | ac25_d_* (the ratios themselves are checked by `contrast.test.ts` in the gate) |
// | AC-25.e | ac25_e_* (the guard's own run is `pnpm -C app/ui test`) |
// | AC-25.f | ac25_f_* |

import { cleanup, fireEvent, screen, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import {
  emitEvent,
  localeSources,
  responseView,
  sendActive,
  userSettings,
} from "../harness";
import { mustRead, repoFiles } from "../m4r/helpers";
import {
  find,
  logRowEls,
  one,
  openRequest,
  settle,
  text,
  tr,
} from "../m7a/helpers";
import {
  M,
  bootMqttSoap,
  currencyWithTree,
  sensorsLive,
  switchIn,
  textNodes,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

/** The en values the contract fixes, per Fluent file. */
const EN: Record<string, Record<string, string>> = {
  protocols: {
    "request-kind-mqtt": "MQTT",
    "request-kind-soap": "SOAP",
    "mqtt-topic": "Topic",
    "mqtt-qos": "QoS",
    "mqtt-qos-0": "0 · At most once",
    "mqtt-qos-1": "1 · At least once",
    "mqtt-qos-2": "2 · Exactly once",
    "mqtt-retain": "Retain",
    "mqtt-payload": "Payload",
    "mqtt-publish": "Publish",
    "mqtt-subscriptions": "Subscriptions",
    "mqtt-filter-placeholder": "Topic filter",
    "mqtt-subscribe": "Subscribe",
    "mqtt-unsubscribe": "Unsubscribe",
    "mqtt-version": "Version",
    "mqtt-version-5": "MQTT 5",
    "mqtt-version-311": "MQTT 3.1.1",
    "mqtt-client-id": "Client ID",
    "mqtt-client-id-placeholder": "Assigned by the broker",
    "mqtt-clean-start": "Clean start",
    "mqtt-keep-alive": "Keep-alive (s)",
    "mqtt-will": "Last will",
    "mqtt-will-topic": "Will topic",
    "mqtt-will-payload": "Will payload",
    "mqtt-will-qos": "Will QoS",
    "mqtt-will-retain": "Retain will",
    "realtime-log-retain": "retained",
    "soap-operations": "Operations",
    "soap-wsdl": "WSDL",
    "soap-wsdl-placeholder": "WSDL URL or workspace file",
    "soap-wsdl-load": "Load WSDL",
    "soap-refetch": "Refetch",
    "soap-search": "Search operations",
    "soap-operations-empty": "Load a WSDL to list its operations.",
    "soap-version-11": "SOAP 1.1",
    "soap-version-12": "SOAP 1.2",
    "soap-tab-envelope": "Envelope",
    "soap-envelope-replace-title": "Replace the envelope?",
    "soap-envelope-replace-confirm": "Replace",
    "soap-fault-title": "SOAP Fault",
    "soap-fault-code": "Code",
    "soap-fault-reason": "Reason",
    "soap-fault-detail": "Detail",
  },
  sidebar: {
    "sidebar-request-new-name-mqtt": "New MQTT Request",
    "sidebar-request-new-name-soap": "New SOAP Request",
    "new-menu-request-mqtt": "MQTT",
    "new-menu-request-soap": "SOAP",
    "ctx-request-kind-mqtt": "MQTT",
    "ctx-request-kind-soap": "SOAP",
  },
  palette: {
    "palette-cmd-new-request-mqtt": "New MQTT request",
    "palette-cmd-new-request-soap": "New SOAP request",
  },
};

/** Contract keys whose en value takes arguments. */
const WITH_ARGS: Record<string, [Record<string, string | number>, string]> = {
  "realtime-log-qos": [{ qos: 1 }, "QoS 1"],
  "realtime-log-packet-id": [{ id: 2 }, "#2"],
  "soap-envelope-replace-body": [
    { operation: "ConvertCurrency" },
    "The envelope was edited. Picking ConvertCurrency replaces it.",
  ],
};

const CODES = [
  "mqtt.connect_refused",
  "mqtt.connack_timeout",
  "mqtt.packet_invalid",
  "mqtt.payload_too_large",
  "mqtt.ping_timeout",
  "mqtt.topic_invalid",
  "mqtt.filter_invalid",
  "mqtt.qos_invalid",
  "mqtt.client_id_required",
  "mqtt.auth_unsupported",
  "mqtt.version_fallback",
  "mqtt.publish_lost",
  "soap.wsdl_invalid",
  "soap.wsdl_unsupported",
  "soap.wsdl_fetch_failed",
  "soap.wsdl_too_large",
  "soap.wsdl_missing",
  "soap.operation_not_found",
  "soap.no_soap_port",
  "soap.fault",
];

/** Message ids (top-level `key =` lines) of a Fluent file. */
function keys(ftl: string): string[] {
  return ftl
    .split("\n")
    .map((l) => /^([a-z][a-z0-9_-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => Boolean(k));
}

const vi = () => userSettings({ onboarding_seen: true, language: "vi" });

describe("AC-25 Fluent keys and codes", () => {
  it("ac25_a_every_contract_key_is_in_en_and_vi", () => {
    const wanted: Record<string, string[]> = {
      protocols: [...Object.keys(EN.protocols), ...Object.keys(WITH_ARGS)],
      sidebar: Object.keys(EN.sidebar),
      palette: Object.keys(EN.palette),
    };
    for (const [file, ids] of Object.entries(wanted)) {
      for (const lang of ["en", "vi"]) {
        const have = keys(mustRead(`locales/${lang}/${file}.ftl`));
        for (const k of ids)
          expect(have, `${lang}/${file}.ftl lacks ${k}`).toContain(k);
      }
    }
  });

  it("ac25_a_en_values_are_the_contract_ones", () => {
    for (const values of Object.values(EN))
      for (const [k, v] of Object.entries(values))
        expect(tr("en", k), k).toBe(v);
    for (const [k, [args, v]] of Object.entries(WITH_ARGS))
      expect(tr("en", k, args), k).toBe(v);
  });

  it("ac25_b_every_new_code_has_an_errors_ftl_key_in_en_and_vi", () => {
    for (const lang of ["en", "vi"]) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of CODES)
        expect(
          have.has(code.replaceAll(".", "-")),
          `${lang} errors.ftl lacks ${code}`,
        ).toBe(true);
    }
  });

  it("ac25_b_fluent_selects_close_with_an_indented_brace", () => {
    for (const lang of ["en", "vi"]) {
      const lines = mustRead(`locales/${lang}/errors.ftl`).split("\n");
      const flush = lines
        .map((l, i) => [i + 1, l] as const)
        .filter(([, l]) => /^\}/.test(l));
      expect(flush, `${lang}/errors.ftl lines`).toEqual([]);
    }
  });
});

describe("AC-25.c editors in vi", () => {
  /** `id`'s vi text is on screen and differs from en, whose text is not, outside the user data `data`. */
  function translated(root: HTMLElement, ids: string[], data?: HTMLElement) {
    const all = data ? text(root).split(text(data)).join(" ") : text(root);
    for (const id of ids) {
      const v = tr("vi", id);
      const e = tr("en", id);
      expect(v, `vi ${id} differs from en`).not.toBe(e);
      expect(all, `vi ${id}`).toContain(v);
      expect(all.split(v).join(""), `en ${id}`).not.toContain(e);
    }
  }

  it("ac25_c_mqtt_editor_in_vi_keeps_topics_and_payloads", async () => {
    await bootMqttSoap({ settings: vi() });
    await sensorsLive();
    const editor = await find("realtime-editor");
    await waitFor(() =>
      translated(editor, [
        "mqtt-topic",
        "mqtt-retain",
        "mqtt-publish",
        "mqtt-subscriptions",
        "mqtt-clean-start",
      ]),
    );
    await waitFor(() => expect(logRowEls().length).toBeGreaterThanOrEqual(7));
    const log = text(one("message-log"));
    expect(log).toContain("sensors/temp");
    expect(log).toContain("21.5");
    expect(text(editor)).toContain("sensors/#");
  });

  it("ac25_c_soap_editor_in_vi_keeps_operation_names", async () => {
    await bootMqttSoap({ settings: vi() });
    const editor = await currencyWithTree();
    // The envelope itself is user data (`<soap:Envelope …>`), not a label.
    await waitFor(() =>
      translated(
        editor,
        ["soap-operations", "soap-wsdl-load", "soap-tab-envelope"],
        one("soap-envelope") ?? undefined,
      ),
    );
    expect(text(one("soap-operations"))).toContain("ConvertCurrency");
    expect(text(one("soap-operations"))).toContain("ListCurrencies");
  });

  it("ac25_c_fault_card_title_in_vi", async () => {
    await bootMqttSoap({ settings: vi(), responseBody: "<x/>" });
    await faultResponse();
    const card = await find("soap-fault");
    expect(tr("vi", "soap-fault-title")).not.toBe(tr("en", "soap-fault-title"));
    expect(text(card)).toContain(tr("vi", "soap-fault-title"));
    expect(text(card)).toContain("Unknown currency XXX");
  });
});

describe("AC-25.d / AC-25.e style guards", () => {
  it("ac25_d_contrast_matrix_covers_the_mqtt_chips_and_the_soap_cards", () => {
    const src = mustRead(
      "app/ui/src/lib/styles/contrast.test.ts",
    ).toLowerCase();
    for (const subject of ["topic", "qos", "retain", "port", "fault"])
      expect(src, `contrast.test.ts lacks ${subject}`).toContain(subject);
  });

  it("ac25_e_hard_coded_style_guard_covers_the_protocol_components", () => {
    const guard = mustRead("app/ui/src/lib/styles/no-hardcoded-style.test.ts");
    const named = /describe\([^)]*components\/protocols/.test(guard);
    const perTree =
      /describe\(`source tree \$\{tree\}`/.test(guard) &&
      guard.includes("/src/lib/components/");
    expect(
      named || perTree,
      "a describe block covers components/protocols",
    ).toBe(true);
    expect(
      repoFiles("app/ui/src/lib/components/protocols").some((p) =>
        p.endsWith("SoapEditor.svelte"),
      ),
    ).toBe(true);
  });

  it("ac25_e_mqtt_toggles_are_kit_switches", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    for (const id of ["mqtt-retain", "mqtt-clean-start", "mqtt-will-retain"]) {
      const s = switchIn(await find(id));
      expect(s.getAttribute("role"), id).toBe("switch");
      // The kit Switch is a native checkbox: its state is `checked`, not an `aria-checked` attribute.
      expect(s, id).toBeInstanceOf(HTMLInputElement);
      expect((s as HTMLInputElement).type, id).toBe("checkbox");
    }
  });
});

// ---------------------------------------------------------------- vi sweep

/** Fluent ids of `file` (any language folder). */
function fileKeys(file: string): string[] {
  const out = new Set<string>();
  for (const [path, src] of Object.entries(localeSources()))
    if (path.endsWith(`/en/${file}.ftl`)) for (const k of keys(src)) out.add(k);
  return [...out];
}

/** `tr` without arguments, or `null` for a message that needs some. */
function plain(lang: string, id: string): string | null {
  try {
    return tr(lang, id).trim();
  } catch {
    return null;
  }
}

/** en texts of `protocols` / `sidebar` / `palette` / `errors` keys whose vi text differs. */
function englishOnly(): Map<string, string> {
  const out = new Map<string, string>();
  for (const file of ["protocols", "sidebar", "palette", "errors"])
    for (const k of fileKeys(file)) {
      const e = plain("en", k);
      if (!e) continue;
      const v = plain("vi", k);
      if (v !== null && v !== e) out.set(e, k);
    }
  return out;
}

/** User data of the Fixture GUI screens (topics, payloads, names, URLs, operation names). */
const USER_DATA = new Set([
  "Sensors",
  "CurrencyConverter",
  "CurrencyConverterSoap",
  "CurrencyConverterSoap12",
  "ConvertCurrency",
  "ListCurrencies",
  "LED on",
  "sensors/#",
  "sensors/led",
  "sensors/temp",
  "on",
  "offline",
  "21.5",
  "9.2",
  "sendrook-1",
]);

function sweep(): void {
  const english = englishOnly();
  const left = textNodes()
    .filter((t) => english.has(t) && !USER_DATA.has(t))
    .map((t) => `${english.get(t)}: "${t}"`);
  expect([...new Set(left)]).toEqual([]);
}

async function faultResponse(): Promise<void> {
  await openRequest(M.currency, true);
  await find("soap-editor");
  const tab = await sendActive();
  emitEvent(`response://${tab}`, "Started");
  emitEvent(`response://${tab}`, {
    Completed: responseView({
      status: 500,
      reason: "Internal Server Error",
      bodyText: "<x/>",
      headers: [["Content-Type", "text/xml; charset=utf-8"]],
      body: { len: 4, mime: "text/xml", is_text: true, wire_len: null },
      warnings: [
        {
          code: "soap.fault",
          args: {
            code: "soap:Client",
            reason: "Unknown currency XXX",
            detail: "<code>E42</code>",
          },
          message: "SOAP Fault",
        },
      ],
    }),
  });
  await screen.findByTestId("status-badge", {}, { timeout: 3000 });
}

describe("AC-25.f vi sweep", () => {
  it("ac25_f_realtime_mqtt_vi_has_no_english_text", async () => {
    await bootMqttSoap({ settings: vi() });
    await sensorsLive();
    await find("realtime-editor");
    await waitFor(() => expect(logRowEls().length).toBeGreaterThanOrEqual(7));
    await settle(50);
    sweep();
  });

  it("ac25_f_soap_vi_has_no_english_text", async () => {
    const result =
      '<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><ConvertCurrencyResponse xmlns="http://example.test/currency"><ConvertCurrencyResult>9.2</ConvertCurrencyResult></ConvertCurrencyResponse></soap:Body></soap:Envelope>';
    await bootMqttSoap({ settings: vi(), responseBody: result });
    await currencyWithTree();
    await fireEvent.click(await find("soap-tab-envelope"));
    const tab = await sendActive();
    emitEvent(`response://${tab}`, "Started");
    emitEvent(`response://${tab}`, {
      Completed: responseView({
        bodyText: result,
        url: "http://127.0.0.1:7300/currency.asmx",
        headers: [["Content-Type", "text/xml; charset=utf-8"]],
        body: {
          len: result.length,
          mime: "text/xml",
          is_text: true,
          wire_len: null,
        },
      } as Json),
    });
    await screen.findByTestId("status-badge", {}, { timeout: 3000 });
    await settle(50);
    sweep();
  });
});
