// Helpers of the MQTT / SOAP acceptance files: the "Fixture GUI" as a mocked IPC world over the M8A one
// (sidebar `Protocols` → GQL Countries, WS Chat stream, SSE Live prices, `Sensors` (MQTT), then
// `SIO Notifications` and `CurrencyConverter` (SOAP)), the 7 MQTT log rows of `realtime-mqtt`, the WSDL
// services of `soap`, `session://<tab>` events, and lookups by `data-testid`, role and Fluent text only.
// `request_edit` applies `Kind`, `Mqtt`, `Soap`, `Url`, `Body` and the other field edits to the mocked
// requests.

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
  arg,
  callCount,
  control,
  emitAll,
  find,
  isOn,
  lastCall,
  openRequest,
  protoTree,
  request,
  selectIn,
  text,
  type Json,
} from "../m7a/helpers";
import {
  P,
  S as S8A,
  atUs,
  dialectRequests,
  dialectWorld,
  openEvent,
} from "../m8a/helpers";

export { P, openEvent, type Json };
export { inputIn, setSwitch, switchIn, switchOn } from "../m8a/helpers";

// ---------------------------------------------------------------- ids

export const M = {
  sensors: "01HXACCEPTM8B0000000SENSRS",
  currency: "01HXACCEPTM8B00000CURRENCY",
  sio: S8A.sio,
  env: "01HXACCEPTM8B0000000LOCENV",
} as const;

// ---------------------------------------------------------------- fixture GUI

export const MQTT_URL = "mqtts://{{brokerHost}}:8883";
export const SOAP_URL = "http://{{soapHost}}/currency.asmx";
export const WSDL_URL = "http://{{soapHost}}/currency.wsdl";
export const ADDRESS = "http://127.0.0.1:7300/currency.asmx";
export const ADDRESS_12 = "http://127.0.0.1:7300/currency12.asmx";
export const ACTION = "http://example.test/currency/ConvertCurrency";
export const NS = "http://example.test/currency";

export const LED_ON = {
  name: "LED on",
  topic: "sensors/led",
  payload: "on",
  qos: 1,
  retain: true,
};

export function sensorsRequest(mqtt: Json = {}): Json {
  return request(M.sensors, "Sensors", "GET", MQTT_URL, {
    kind: "mqtt",
    mqtt: {
      client_id: "sendrook-1",
      keep_alive_s: 60,
      will: {
        topic: "devices/sendrook-1/status",
        payload: "offline",
        qos: 1,
        retain: true,
      },
      subscriptions: [{ filter: "sensors/#", qos: 1 }],
      messages: [LED_ON],
      ...mqtt,
    },
  });
}

/** The empty 1.1 envelope a new SOAP request starts with. */
export const EMPTY_ENVELOPE =
  '<?xml version="1.0" encoding="utf-8"?>\n<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/">\n  <soap:Body>\n  </soap:Body>\n</soap:Envelope>\n';

/** The `ConvertCurrency` envelope `USD` → `EUR`, `10` of the fixture request. */
export const USD_ENVELOPE = [
  '<?xml version="1.0" encoding="utf-8"?>',
  `<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:tns="${NS}">`,
  "  <soap:Body>",
  "    <tns:ConvertCurrency>",
  "      <tns:From>USD</tns:From>",
  "      <tns:To>EUR</tns:To>",
  "      <tns:Amount>10</tns:Amount>",
  "    </tns:ConvertCurrency>",
  "  </soap:Body>",
  "</soap:Envelope>",
  "",
].join("\n");

/** What `soap_envelope` answers for any operation. */
export const SAMPLE_ENVELOPE = [
  '<?xml version="1.0" encoding="utf-8"?>',
  `<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" xmlns:tns="${NS}">`,
  "  <soap:Body>",
  "    <tns:ConvertCurrency>",
  "      <tns:From></tns:From>",
  "      <tns:To></tns:To>",
  "      <tns:Amount>0</tns:Amount>",
  "    </tns:ConvertCurrency>",
  "  </soap:Body>",
  "</soap:Envelope>",
  "",
].join("\n");

export const xmlBody = (text: string): Json => ({
  type: "raw",
  lang: "xml",
  text,
});

export function currencyRequest(
  soap: Json = {},
  body: string = USD_ENVELOPE,
): Json {
  return request(M.currency, "CurrencyConverter", "POST", SOAP_URL, {
    kind: "soap",
    body: xmlBody(body),
    soap: {
      wsdl: WSDL_URL,
      service: "CurrencyConverter",
      port: "CurrencyConverterSoap",
      operation: "ConvertCurrency",
      action: ACTION,
      ...soap,
    },
  });
}

/** `CurrencyConverter` before any operation was picked: WSDL only, empty envelope. */
export function freshCurrencyRequest(): Json {
  return request(M.currency, "CurrencyConverter", "POST", SOAP_URL, {
    kind: "soap",
    body: xmlBody(EMPTY_ENVELOPE),
    soap: { wsdl: WSDL_URL },
  });
}

const operations = (): Json[] => [
  {
    name: "ConvertCurrency",
    action: ACTION,
    style: "document",
    input: `{${NS}}ConvertCurrency`,
  },
  {
    name: "ListCurrencies",
    action: "",
    style: "rpc",
    input: `{${NS}/rpc}ListCurrencies`,
  },
];

/** The `SoapServices` of the WSDL sample: 1 service, 2 ports. */
export function soapServices(): Json {
  return {
    fetched_unix_ms: new Date(2026, 11, 14, 9, 0).getTime(),
    services: [
      {
        name: "CurrencyConverter",
        ports: [
          {
            name: "CurrencyConverterSoap",
            version: "soap11",
            address: ADDRESS,
            operations: operations(),
          },
          {
            name: "CurrencyConverterSoap12",
            version: "soap12",
            address: ADDRESS_12,
            operations: operations(),
          },
        ],
      },
    ],
  };
}

/** The M8A requests with `Sensors` right after `Live prices` and `CurrencyConverter` after the SIO row. */
export function mqttSoapRequests(
  sensors: Json = sensorsRequest(),
  currency: Json = currencyRequest(),
): Record<string, Json> {
  const base = dialectRequests();
  const out: Record<string, Json> = {};
  for (const [id, r] of Object.entries(base)) {
    out[id] = r;
    if (id === P.prices) out[M.sensors] = sensors;
  }
  out[M.currency] = currency;
  return out;
}

const FIELD: Record<string, string> = {
  Kind: "kind",
  Mqtt: "mqtt",
  Soap: "soap",
  Socketio: "socketio",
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

/** Auto headers of a SOAP 1.1 request, as `request_auto_headers` lists them. */
export const SOAP_AUTO_HEADERS: Json[] = [
  {
    name: "Content-Type",
    value: "text/xml; charset=utf-8",
    disabled: false,
    overridden: false,
  },
  {
    name: "SOAPAction",
    value: `"${ACTION}"`,
    disabled: false,
    overridden: false,
  },
  { name: "Host", value: "127.0.0.1:7300", disabled: false, overridden: false },
];

/** The Fixture GUI world with the MQTT / SOAP commands answered and their edits applied. */
export function mqttSoapWorld(
  patch: Partial<World> = {},
  requests: Record<string, Json> = mqttSoapRequests(),
): Partial<World> {
  const edited = new Set<string>();
  const draft = (id: string) => ({
    request: requests[id],
    dirty: edited.has(id),
    conflict: null,
  });
  return dialectWorld(
    {
      envSnapshot: envSnapshot({
        environments: [
          environment(M.env, "Local", [
            variable("countriesApi", "http://127.0.0.1:4000"),
            variable("chatHost", "127.0.0.1:7000"),
            variable("sseHost", "127.0.0.1:7100"),
            variable("sioHost", "127.0.0.1:7200"),
            variable("brokerHost", "localhost"),
            variable("soapHost", "127.0.0.1:7300"),
            variable("apiKey", "k-plain"),
            variable("continent", "AS"),
          ]),
        ],
        active: M.env,
        revision: 1,
      }),
      settings: userSettings({ onboarding_seen: true }),
      autoHeaders: SOAP_AUTO_HEADERS,
      ...patch,
      handlers: {
        item_create: (a: Json) => {
          const kind = arg(a, "request_kind") ?? "http";
          const extra: Json = { kind };
          if (kind === "mqtt") extra.mqtt = {};
          if (kind === "soap") {
            extra.soap = {};
            extra.body = xmlBody(EMPTY_ENVELOPE);
          }
          requests[P.created] = request(
            P.created,
            a.name,
            kind === "graphql" || kind === "soap" ? "POST" : "GET",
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
          if (kind === "Kind" && value === "mqtt" && !next.mqtt) next.mqtt = {};
          if (kind === "Kind" && value === "soap" && !next.soap) next.soap = {};
          requests[a.id] = next;
          edited.add(a.id);
          return draft(a.id);
        },
        session_publish: () => null,
        session_subscribe: () => null,
        session_unsubscribe: () => null,
        soap_operations: () => soapServices(),
        soap_envelope: () => SAMPLE_ENVELOPE,
        ...(patch.handlers ?? {}),
      },
    },
    requests,
  );
}

export async function bootMqttSoap(
  patch: Partial<World> = {},
  requests?: Record<string, Json>,
) {
  const booted = await bootWorkspace(mqttSoapWorld(patch, requests));
  recordOrder();
  return booted;
}

// ---------------------------------------------------------------- IPC order

/** Commands in call order since `bootMqttSoap`. */
export const order: string[] = [];

function recordOrder() {
  order.length = 0;
  const internals = (window as Json).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = (cmd: string, args: Json, ...rest: unknown[]) => {
    if (!cmd.startsWith("plugin:")) order.push(cmd);
    return invoke(cmd, args, ...rest);
  };
}

/** `request_edit` calls carrying an edit of `kind` (`Kind`, `Mqtt`, `Soap`, `Url`, …), in order. */
export function editsOf(kind: string): Json[] {
  return (calls("request_edit" as never) as Json[])
    .filter((c) => c.edit && kind in c.edit)
    .map((c) => c.edit[kind]);
}

// ---------------------------------------------------------------- session log

/** A `message` event of an MQTT session (`SessionMessage` with `event` / `topic` / `qos` / …). */
export function mqttMessage(
  seq: number,
  dir: "sent" | "received" | "info",
  kind: string,
  preview: string,
  extra: {
    event?: string;
    topic?: string;
    qos?: number;
    retain?: boolean;
    packet_id?: number;
  } = {},
): Json {
  return {
    type: "message",
    seq,
    dir,
    at_unix_us: atUs(9, 41, seq),
    kind,
    preview,
    size: preview.length,
    sse_event: null,
    sse_id: null,
    ...extra,
  };
}

/** The 7 rows of the `realtime-mqtt` log, in order. */
export function mqttRows(): Json[] {
  return [
    mqttMessage(
      1,
      "sent",
      "event",
      '{"version":"5","client_id":"sendrook-1","clean_start":true,"keep_alive_s":60}',
      { event: "CONNECT" },
    ),
    mqttMessage(
      2,
      "received",
      "open",
      '{"version":"5","session_present":false,"reason":"success"}',
      { event: "CONNACK" },
    ),
    mqttMessage(3, "sent", "event", '[{"filter":"sensors/#","qos":1}]', {
      event: "SUBSCRIBE",
      packet_id: 1,
    }),
    mqttMessage(4, "received", "ack", "[1]", {
      event: "SUBACK",
      packet_id: 1,
    }),
    mqttMessage(5, "received", "text", "21.5", {
      event: "PUBLISH",
      topic: "sensors/temp",
      qos: 1,
      retain: true,
      packet_id: 7,
    }),
    mqttMessage(6, "sent", "text", "on", {
      event: "PUBLISH",
      topic: "sensors/led",
      qos: 1,
      retain: true,
      packet_id: 2,
    }),
    mqttMessage(7, "received", "ack", "success", {
      event: "PUBACK",
      packet_id: 2,
    }),
  ];
}

// ---------------------------------------------------------------- flows

/** Opens `Sensors` and clicks `realtime-connect`; returns the tab `session_open` got. */
export async function connectSensors(): Promise<string> {
  await openRequest(M.sensors, true);
  const before = callCount("session_open");
  await fireEvent.click(await find("realtime-connect"));
  await waitFor(() => expect(callCount("session_open")).toBe(before + 1));
  return arg(lastCall("session_open"), "tab_id") as string;
}

/** `Sensors` connected, `open` received and `rows` logged; returns its tab. */
export async function sensorsLive(rows: Json[] = mqttRows()): Promise<string> {
  const tab = await connectSensors();
  await emitAll(tab, [openEvent(), ...rows]);
  return tab;
}

/** Opens `CurrencyConverter` and waits for its editor. */
export async function openCurrency(): Promise<HTMLElement> {
  await openRequest(M.currency, true);
  return find("soap-editor");
}

/** Opens `CurrencyConverter`, loads its WSDL and waits for the operation tree. */
export async function currencyWithTree(): Promise<HTMLElement> {
  const editor = await openCurrency();
  const before = callCount("soap_operations");
  await fireEvent.click(await find("soap-wsdl-load"));
  await waitFor(() =>
    expect(callCount("soap_operations")).toBeGreaterThan(before),
  );
  await find("soap-operation");
  return editor;
}

/** The `soap-operation` rows named `name`, in tree order. */
export function operationRows(name: string): HTMLElement[] {
  return Array.from(
    document.querySelectorAll<HTMLElement>('[data-testid="soap-operation"]'),
  ).filter((el) => text(el) === name || el.getAttribute("title") === name);
}

// ---------------------------------------------------------------- DOM

/** The label shown by a pop-up (`<select>` → its selected option) or a plain control. */
export function shownLabel(el: HTMLElement): string {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector("select");
  if (s) return text(s.selectedOptions[0] ?? null);
  return text(el);
}

/** Option labels of a pop-up or the controls of a segmented control. */
export function choices(el: HTMLElement): string[] {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector("select");
  if (s) return Array.from(s.options).map((o) => text(o));
  return Array.from(
    el.querySelectorAll<HTMLElement>(
      'button, [role="radio"], [role="option"], [role="tab"]',
    ),
  ).map((c) => text(c));
}

/** The QoS a QoS control shows (`0`, `1` or `2`, the first digit of its selected label). */
export function qosOf(el: HTMLElement): string {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector("select");
  if (s) return (text(s.selectedOptions[0] ?? null) || s.value).charAt(0);
  const on = Array.from(
    el.querySelectorAll<HTMLElement>(
      'button, [role="radio"], [role="option"], [role="tab"]',
    ),
  ).find(isOn);
  return text(on ?? null).charAt(0);
}

/** Picks QoS `n` on a pop-up or segmented QoS control. */
export async function chooseQos(el: HTMLElement, n: 0 | 1 | 2): Promise<void> {
  const s = el instanceof HTMLSelectElement ? el : el.querySelector("select");
  if (s) {
    const sel = selectIn(el);
    const opt = Array.from(sel.options).find(
      (o) => o.value === String(n) || text(o).startsWith(String(n)),
    );
    if (!opt) throw new Error(`no QoS ${n} option`);
    sel.value = opt.value;
    await fireEvent.change(sel, { target: { value: opt.value } });
    return;
  }
  await fireEvent.click(control(el, String(n)));
}

/** Whether a disclosure (`<details>` or a control with `aria-expanded`) is open. */
export function expanded(el: HTMLElement): boolean {
  if (el instanceof HTMLDetailsElement) return el.open;
  const inner = el.closest("details");
  if (inner) return inner.open;
  const toggle = el.matches("[aria-expanded]")
    ? el
    : el.querySelector<HTMLElement>("[aria-expanded]");
  if (!toggle) throw new Error(`${el.dataset.testid} has no disclosure`);
  return toggle.getAttribute("aria-expanded") === "true";
}

/** Clicks the toggle of a disclosure. */
export async function toggleDisclosure(el: HTMLElement): Promise<void> {
  const details = el instanceof HTMLDetailsElement ? el : el.closest("details");
  const toggle =
    details?.querySelector<HTMLElement>("summary") ??
    (el.matches("[aria-expanded]")
      ? el
      : el.querySelector<HTMLElement>("[aria-expanded]")) ??
    el;
  await fireEvent.click(toggle);
}

/** The open confirm dialog (`alertdialog` or `dialog`) whose text contains `title`. */
export async function confirmDialog(title: string): Promise<HTMLElement> {
  return waitFor(() => {
    const d = Array.from(
      document.querySelectorAll<HTMLElement>(
        '[role="alertdialog"], [role="dialog"]',
      ),
    ).find((el) => text(el).includes(title));
    if (!d) throw new Error(`no dialog "${title}"`);
    return d;
  });
}

/** Every non-empty text node under `root`, trimmed. */
export function textNodes(root: Node = document.body): string[] {
  const out: string[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    const parent = n.parentElement;
    if (parent && parent.closest("script, style")) continue;
    const t = (n.textContent ?? "").replace(/\s+/g, " ").trim();
    if (t) out.push(t);
  }
  return out;
}
