// The MQTT and SOAP request kinds in the main window: `kindLook` and the MQTT / SOAP badges, every way to
// create one (sidebar `+`, row context menu, palette, shortcut sheet) or change a request to one
// (`Request Kind ▸`), where the kinds sit in the kind lists, and the editor each kind opens in the
// request pane. World: the Fixture GUI of `helpers.ts`.
//
// | Clause      | Tests |
// | AC-03.e     | ac03_e_* |
// | AC-03.f     | ac03_f_* |
// | AC-03.g     | ac03_g_* |
// | AC-03.h     | not here: the native `New Request ▸` submenu is [manual] |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { executeCommand } from "../../../src/lib/commands";
import {
  menuItem,
  menus,
  openMenu,
  press,
  row,
  tabIds,
  userSettings,
  type MenuItem,
} from "../harness";
import { openPalette, query, runFromPalette, waitOption } from "../m2/helpers";
import { load } from "../m4r/helpers";
import {
  arg,
  callCount,
  control,
  find,
  isOn,
  lastCall,
  one,
  openRequest,
  settle,
  text,
  tr,
} from "../m7a/helpers";
import { M, P, bootMqttSoap, choices, editsOf, type Json } from "./helpers";
import { listLabels } from "../../../src/test/picker";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const KINDS = ["mqtt", "soap"] as const;
const ALL_KINDS = [
  "http",
  "graphql",
  "websocket",
  "sse",
  "grpc",
  "mcp",
  "socketio",
  "mqtt",
  "soap",
];

function sub(menu: MenuItem): MenuItem[] {
  return (menu.items ?? []).filter((e) => "id" in e) as MenuItem[];
}

/** Action entries of `items`, submenus included, in order. */
function flat(items: Json[]): MenuItem[] {
  const out: MenuItem[] = [];
  for (const i of items) {
    if (typeof i.action === "function") out.push(i);
    out.push(...flat(i.items ?? []));
  }
  return out;
}

/** The action entry with id `id` or label `label` in `items`, submenus included. */
function entry(items: Json[], id: string, label: string): MenuItem | undefined {
  return flat(items).find((i) => i.id === id || i.label === label);
}

const newId = (kind: string) => `new-menu-request-${kind}`;
const newLabel = (kind: string) => tr("en", newId(kind));

/** `mqtt` and `soap` right after `socketio` in a list of kind keys. */
function afterSocketio(keys: string[]): void {
  const sio = keys.indexOf("socketio");
  expect(sio, keys.join(", ")).toBeGreaterThanOrEqual(0);
  expect(keys.slice(sio, sio + 3), keys.join(", ")).toEqual([
    "socketio",
    "mqtt",
    "soap",
  ]);
}

async function created(kind: string): Promise<void> {
  await waitFor(() => expect(callCount("item_create")).toBeGreaterThan(0));
  expect(arg(lastCall("item_create"), "request_kind")).toBe(kind);
  await waitFor(() => expect(tabIds()).toContain(P.created));
}

async function openPlusMenu(): Promise<Json[]> {
  const before = menus.length;
  await fireEvent.click(await find("sidebar-new-request"));
  const plus = await waitFor(() => {
    if (menus.length === before) throw new Error("no + menu");
    return menus[menus.length - 1];
  });
  return plus.items as Json[];
}

describe("AC-03.e creating and converting MQTT / SOAP requests", () => {
  it("ac03_e_plus_menu_offers_mqtt_and_soap_and_creates_them", async () => {
    for (const kind of KINDS) {
      cleanup();
      await bootMqttSoap();
      const items = await openPlusMenu();
      for (const k of KINDS)
        expect(
          entry(items, newId(k), newLabel(k)),
          `+ menu lacks ${newLabel(k)}`,
        ).toBeDefined();
      await entry(items, newId(kind), newLabel(kind))!.action();
      await created(kind);
    }
  });

  it("ac03_e_row_context_menu_offers_new_mqtt_and_soap", async () => {
    await bootMqttSoap();
    const { menu } = await openMenu(await row(P.protocols));
    const newRequest = sub(menuItem(menu, "ctx-new-request"));
    for (const k of KINDS)
      expect(
        entry(newRequest, newId(k), newLabel(k)),
        `row menu lacks ${newLabel(k)}`,
      ).toBeDefined();
    await entry(newRequest, newId("soap"), newLabel("soap"))!.action();
    await created("soap");
  });

  it("ac03_e_request_kind_menu_edits_the_kind_to_mqtt_and_soap", async () => {
    await bootMqttSoap();
    const { menu } = await openMenu(await row(P.getJson));
    const items = sub(menuItem(menu, "ctx-request-kind"));
    const mqtt = items.find((i) => i.id === "ctx-request-kind-mqtt");
    expect(mqtt, items.map((i) => i.id).join(", ")).toBeDefined();
    expect(mqtt!.label).toBe(tr("en", "ctx-request-kind-mqtt"));
    await mqtt!.action();
    await waitFor(() => expect(editsOf("Kind")).toEqual(["mqtt"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.getJson,
      edit: { Kind: "mqtt" },
    });

    const again = await openMenu(await row(P.postJson));
    const soap = sub(menuItem(again.menu, "ctx-request-kind")).find(
      (i) => i.id === "ctx-request-kind-soap",
    );
    expect(soap).toBeDefined();
    expect(soap!.label).toBe(tr("en", "ctx-request-kind-soap"));
    await soap!.action();
    await waitFor(() => expect(editsOf("Kind")).toEqual(["mqtt", "soap"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.postJson,
      edit: { Kind: "soap" },
    });
  });
});

describe("AC-03.f palette, shortcut sheet and kind lists", () => {
  it("ac03_f_palette_runs_new_request_mqtt_and_soap", async () => {
    await bootMqttSoap();
    await openPalette();
    await query(">");
    for (const k of KINDS) {
      const el = await waitOption(`new-request-${k}`);
      expect(text(el)).toContain(tr("en", `palette-cmd-new-request-${k}`));
    }
    press("Escape", {}, document.activeElement ?? document.body);
    await settle();
    for (const [i, k] of KINDS.entries()) {
      await runFromPalette(`new-request-${k}`);
      await waitFor(() => expect(callCount("item_create")).toBe(i + 1));
      expect(arg(lastCall("item_create"), "request_kind")).toBe(k);
      await waitFor(() => expect(tabIds()).toContain(P.created));
    }
  });

  it("ac03_f_shortcut_sheet_lists_new_mqtt_and_soap_requests", async () => {
    // The sheet lists the commands that have a shortcut; these two have none by default, so bind them.
    const key = (k: string) => ({
      key: k,
      code: `Key${k.toUpperCase()}`,
      mod_key: true,
      alt: true,
      shift: true,
    });
    await bootMqttSoap({
      settings: userSettings({
        onboarding_seen: true,
        shortcuts: {
          "new-request-mqtt": [key("q")],
          "new-request-soap": [key("o")],
        },
      }),
    });
    await executeCommand("cheatsheet");
    const sheet = await find("cheatsheet");
    for (const k of KINDS)
      expect(text(sheet)).toContain(tr("en", `palette-cmd-new-request-${k}`));
  });

  it("ac03_f_row_menus_list_mqtt_and_soap_after_socketio", async () => {
    await bootMqttSoap();
    const { menu } = await openMenu(await row(P.getJson));
    const kinds = sub(menuItem(menu, "ctx-request-kind")).map((i) =>
      String(i.id).replace("ctx-request-kind-", ""),
    );
    afterSocketio(kinds);

    const items = await openPlusMenu();
    const byLabel = new Map(ALL_KINDS.map((k) => [newLabel(k), k]));
    const fromPlus = flat(items)
      .map((i) =>
        String(i.id ?? "").startsWith("new-menu-request-")
          ? String(i.id).replace("new-menu-request-", "")
          : byLabel.get(String(i.label)),
      )
      .filter((k): k is string => Boolean(k));
    afterSocketio(fromPlus);
  });

  it("ac03_f_method_pop_up_lists_mqtt_and_soap_after_socketio", async () => {
    await bootMqttSoap();
    await openRequest(P.getJson, true);
    const labels = await listLabels(await find("method-select"));
    const keyOf = new Map(
      ["socketio", "mqtt", "soap"].map((k) => [
        tr("en", `request-kind-${k}`),
        k,
      ]),
    );
    afterSocketio(labels.map((l) => keyOf.get(l) ?? l));
  });

  it("ac03_f_soap_kind_pop_up_lists_mqtt_and_soap_after_socketio", async () => {
    await bootMqttSoap();
    await openRequest(M.currency, true);
    const labels = await listLabels(await find("soap-kind"));
    const keyOf = new Map(
      ["socketio", "mqtt", "soap"].flatMap((k) => [
        [tr("en", `request-kind-${k}`), k],
        [k.toUpperCase(), k],
      ]),
    );
    afterSocketio(labels.map((l) => keyOf.get(l) ?? l));
  });
});

describe("AC-03.g kind looks and editors", () => {
  it("ac03_g_kind_look_maps_mqtt_to_m_stream_and_soap_to_m_other", async () => {
    const m = await load<Json>("lib/ui/method.ts");
    expect(m.kindLook("mqtt", "GET")).toEqual({
      cls: "m-stream",
      short: "MQTT",
    });
    expect(m.kindLook("soap", "POST")).toEqual({
      cls: "m-other",
      short: "SOAP",
    });
  });

  it("ac03_g_sidebar_rows_show_mqtt_and_soap_badges_with_the_kind_title", async () => {
    await bootMqttSoap();
    const mqtt = (await row(M.sensors)).querySelector(".m-stream");
    expect(text(mqtt)).toBe("MQTT");
    expect(mqtt!.getAttribute("title")).toBe(tr("en", "request-kind-mqtt"));
    const soap = (await row(M.currency)).querySelector(".m-other");
    expect(text(soap)).toBe("SOAP");
    expect(soap!.getAttribute("title")).toBe(tr("en", "request-kind-soap"));
  });

  it("ac03_g_mqtt_request_opens_the_realtime_editor_with_mqtt_chosen", async () => {
    await bootMqttSoap();
    await openRequest(M.sensors, true);
    const editor = await find("realtime-editor");
    expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
    const seg = await find("realtime-kind");
    await waitFor(() =>
      expect(isOn(control(seg, tr("en", "realtime-kind-mqtt")))).toBe(true),
    );
    expect(one("soap-editor")).toBeNull();
    expect(one("request-editor")).toBeNull();
  });

  it("ac03_g_soap_request_opens_the_soap_editor", async () => {
    await bootMqttSoap();
    await openRequest(M.currency, true);
    const editor = await find("soap-editor");
    expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
    expect(one("realtime-editor")).toBeNull();
    expect(one("request-editor")).toBeNull();
  });
});
