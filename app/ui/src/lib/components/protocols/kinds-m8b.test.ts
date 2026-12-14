// The MQTT and SOAP request kinds in the UI: their badge and its tooltip, creating one (sidebar `+`,
// right-click New Request, palette), switching a request to one (Request Kind pop-ups) and the editor
// the request pane loads for each.
//
// Clause → test:
//   AC-03.e create, Request Kind    ac03_e_*
//   AC-03.f palette, kind lists     ac03_f_*
//   AC-03.g kind look, editor       ac03_g_*

import { cleanup, fireEvent, render, waitFor } from "@testing-library/svelte";
import { get } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  bootWorkspace,
  calls,
  menus,
  openMenu,
  openRequest,
  request,
  row,
  tabRequestId,
  tabs as tabEls,
  type Json,
} from "../../../../tests/acceptance/harness";
import type { ShortcutBinding } from "../../bindings";
import { COMMAND_IDS, executeCommand } from "../../commands";
import { setLang, t } from "../../i18n";
import type { MenuEntry } from "../../native-menu";
import { tabs } from "../../stores/tabs";
import { kindLook } from "../../ui/method";
import CheatSheet from "../shortcuts/CheatSheet.svelte";

const id = (s: string) => `01HXM8BK${s}`.padEnd(26, "0");
const PROTOCOLS = id("C1");
const SENSORS = id("R1");
const CONVERTER = id("R2");
const PING = id("R3");
const COUNTRIES = id("R4");

const KINDS = ["mqtt", "soap"] as const;
type Kind = (typeof KINDS)[number];
/** The id `item_create` returns for a new request of each kind, so a test can tell them apart. */
const CREATED: Record<Kind, string> = { mqtt: id("R8"), soap: id("R9") };
/** The badge each kind draws (AC-03.g). */
const LOOK: Record<Kind, { cls: string; short: string }> = {
  mqtt: { cls: "m-stream", short: "MQTT" },
  soap: { cls: "m-other", short: "SOAP" },
};

const ENVELOPE =
  '<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Header/><soap:Body/></soap:Envelope>';

function requests(): Record<string, Json> {
  return {
    [SENSORS]: request(SENSORS, "Sensors", "GET", "mqtt://broker.test:1883", {
      kind: "mqtt",
      mqtt: {},
    }),
    [CONVERTER]: request(
      CONVERTER,
      "CurrencyConverter",
      "POST",
      "https://soap.test/convert",
      {
        kind: "soap",
        body: { type: "raw", lang: "xml", text: ENVELOPE },
        soap: {},
      },
    ),
    [PING]: request(PING, "Ping", "GET", "https://api.test/ping"),
    [COUNTRIES]: request(
      COUNTRIES,
      "Countries",
      "POST",
      "{{countriesApi}}/graphql",
      {
        kind: "graphql",
        body: {
          type: "graphql",
          query: "query Countries { continent { name } }",
        },
      },
    ),
    [CREATED.mqtt]: request(CREATED.mqtt, "New MQTT Request", "GET", "", {
      kind: "mqtt",
      mqtt: {},
    }),
    [CREATED.soap]: request(CREATED.soap, "New SOAP Request", "POST", "", {
      kind: "soap",
      body: { type: "raw", lang: "xml", text: ENVELOPE },
      soap: {},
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

function treeWith(extra: Json[] = []): Json {
  const reqs = requests();
  return {
    root: "/w",
    name: "m8b-api",
    read_only: false,
    nodes: [
      {
        id: PROTOCOLS,
        kind: "Collection",
        name: "Protocols",
        method: null,
        url: null,
        request_kind: null,
        children: [SENSORS, CONVERTER, PING, COUNTRIES]
          .map((k) => leaf(reqs[k]))
          .concat(extra),
      },
    ],
  };
}

async function boot() {
  let tree = treeWith();
  const created: Json[] = [];
  await bootWorkspace({
    requests: requests(),
    handlers: {
      workspace_open: () => ({ tree, warnings: [] }),
      workspace_tree: () => tree,
      item_create: (a: Json) => {
        const kind = a.requestKind as Kind;
        created.push(leaf(requests()[CREATED[kind]]));
        tree = treeWith(created);
        return [CREATED[kind], tree];
      },
    },
  });
  await executeCommand("expand-all");
  await row(SENSORS);
}

/** Every entry of `items`, submenus included, depth first. */
function flat(items: MenuEntry[]): MenuEntry[] {
  return items.flatMap((e) => ("items" in e ? [e, ...flat(e.items)] : [e]));
}

/** The entry of `items` (submenus included) that `match` picks; fails when there is none. */
function entry(
  items: MenuEntry[],
  match: (e: Extract<MenuEntry, { id: string }>) => boolean,
) {
  const found = flat(items).find((e) => "id" in e && match(e));
  if (!found || !("action" in found)) throw new Error("no such menu entry");
  return found;
}

const activeRequest = () => {
  const state = get(tabs);
  return state.items.find((tab) => tab.id === state.active)?.requestId;
};

const createdKinds = () =>
  (calls("item_create") as Json[]).map((a) => a.requestKind);

function kindEdits(): Json[] {
  return (calls("request_edit") as Json[]).filter(
    (a) => a.edit && "Kind" in a.edit,
  );
}

const optionLabels = (select: HTMLSelectElement) =>
  Array.from(select.options).map((o) => o.textContent?.trim() ?? "");

/** The pop-up in the request pane that offers the MQTT kind (by its `request-kind-mqtt` label). */
function kindPopup(): Promise<HTMLSelectElement> {
  return waitFor(
    () => {
      const selects = Array.from(
        document.querySelectorAll<HTMLSelectElement>(
          '[data-testid="request-pane"] select',
        ),
      );
      return (
        selects.find((s) => optionLabels(s).includes(t("request-kind-mqtt"))) ??
        Promise.reject(new Error("no kind pop-up offers MQTT"))
      );
    },
    { timeout: 3000 },
  );
}

async function chooseLabel(select: HTMLSelectElement, label: string) {
  const option = Array.from(select.options).find(
    (o) => o.textContent?.trim() === label,
  );
  if (!option) throw new Error(`no option ${label}`);
  select.value = option.value;
  await fireEvent.change(select, { target: { value: option.value } });
}

/** Waits until the realtime editor shows inside the request pane. */
async function realtimeEditor(): Promise<HTMLElement> {
  const editor = await waitFor(
    () =>
      document.querySelector<HTMLElement>('[data-testid="realtime-editor"]') ??
      Promise.reject(new Error("no realtime-editor")),
    { timeout: 3000 },
  );
  expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
  return editor;
}

/** Waits until the request pane shows `requestId` with an editor in it that is not the realtime one. */
async function nonRealtimePane(requestId: string) {
  await waitFor(
    () => {
      const pane = document.querySelector<HTMLElement>(
        `[data-testid="request-pane"][data-request-id="${requestId}"]`,
      );
      expect(
        pane?.querySelector(
          '[data-testid="url-input"], [data-testid="soap-editor"], [data-testid="method-select"]',
        ),
      ).not.toBeNull();
    },
    { timeout: 3000 },
  );
  expect(document.querySelector('[data-testid="realtime-editor"]')).toBeNull();
}

/** Waits until the editor for `kind` shows: MQTT in the realtime editor, SOAP anywhere but there. */
async function editorOf(kind: Kind, requestId: string) {
  if (kind === "mqtt") await realtimeEditor();
  else await nonRealtimePane(requestId);
}

beforeEach(() => setLang("en"));
afterEach(() => {
  cleanup();
  setLang("en");
});

describe("kind look and badge", () => {
  it("ac03_g_kind_look_draws_mqtt_as_m_stream_and_soap_as_m_other", () => {
    expect(kindLook("mqtt", "GET")).toEqual(LOOK.mqtt);
    expect(kindLook("soap", "POST")).toEqual(LOOK.soap);
  });

  it("ac03_g_sidebar_badges_carry_the_kind_tooltip", async () => {
    await boot();
    for (const [rid, kind] of [
      [SENSORS, "mqtt"],
      [CONVERTER, "soap"],
    ] as const) {
      const badge = (await row(rid)).querySelector<HTMLElement>(
        `.${LOOK[kind].cls}`,
      );
      expect(badge?.textContent?.trim()).toBe(LOOK[kind].short);
      expect(badge?.title).toBe(t(`request-kind-${kind}`));
    }
  });
});

describe("creating an MQTT or SOAP request", () => {
  it("ac03_e_plus_menu_offers_mqtt_and_soap_and_creates_and_opens_them", async () => {
    await boot();
    await fireEvent.click(await row(PROTOCOLS));
    for (const kind of KINDS) {
      const before = menus.length;
      await fireEvent.click(
        document.querySelector<HTMLElement>(
          '[data-testid="sidebar-new-request"]',
        )!,
      );
      await waitFor(() => expect(menus.length).toBe(before + 1));
      const ids = flat(menus[menus.length - 1].items).flatMap((e) =>
        "id" in e ? [e.id] : [],
      );
      // After Socket.IO, MQTT then SOAP (AC-03.f).
      const at = ids.indexOf("new-menu-request-socketio");
      expect(ids.slice(at, at + 3)).toEqual([
        "new-menu-request-socketio",
        "new-menu-request-mqtt",
        "new-menu-request-soap",
      ]);
      const item = entry(
        menus[menus.length - 1].items,
        (e) => e.id === `new-menu-request-${kind}`,
      );
      expect(item.label).toBe(t(`new-menu-request-${kind}`));
      await item.action();
      await waitFor(() => expect(createdKinds().at(-1)).toBe(kind));
      expect(calls("item_create").at(-1)).toEqual(
        expect.objectContaining({
          parent: { Collection: PROTOCOLS },
          kind: "Request",
        }),
      );
      await waitFor(() => expect(activeRequest()).toBe(CREATED[kind]));
      await editorOf(kind, CREATED[kind]);
      await fireEvent.click(await row(PROTOCOLS));
    }
  });

  it("ac03_e_right_click_new_request_offers_mqtt_and_soap", async () => {
    await boot();
    for (const kind of KINDS) {
      const { menu } = await openMenu(await row(PROTOCOLS));
      const item = entry(
        menu.items,
        (e) =>
          e.id.endsWith(`-${kind}`) &&
          e.label === t(`new-menu-request-${kind}`),
      );
      await item.action();
      await waitFor(() => expect(createdKinds().at(-1)).toBe(kind));
      expect(calls("item_create").at(-1)).toEqual(
        expect.objectContaining({
          parent: { Collection: PROTOCOLS },
          kind: "Request",
        }),
      );
    }
  });

  it("ac03_f_palette_lists_and_runs_new_request_mqtt_and_soap", async () => {
    expect(COMMAND_IDS).toContain("new-request-mqtt");
    expect(COMMAND_IDS).toContain("new-request-soap");
    await boot();
    for (const kind of KINDS) {
      await executeCommand("palette");
      const input = await waitFor(
        () =>
          document.querySelector<HTMLInputElement>(
            '[data-testid="palette-input"]',
          ) ?? Promise.reject(new Error("no palette")),
      );
      await fireEvent.input(input, { target: { value: "new" } });
      const option = await waitFor(
        () =>
          document.querySelector<HTMLElement>(
            `[data-testid="palette-row"][data-id="new-request-${kind}"]`,
          ) ?? Promise.reject(new Error(`no new-request-${kind}`)),
      );
      expect(option.textContent).toContain(
        t(`palette-cmd-new-request-${kind}`),
      );
      await fireEvent.keyDown(input, { key: "Escape" });

      await executeCommand(`new-request-${kind}`);
      await waitFor(() => expect(createdKinds().at(-1)).toBe(kind));
      expect(calls("item_create").at(-1)).toEqual(
        expect.objectContaining({ kind: "Request", requestKind: kind }),
      );
      await waitFor(() => expect(activeRequest()).toBe(CREATED[kind]));
      const tab = await waitFor(
        () =>
          tabEls().find((el) => tabRequestId(el) === CREATED[kind]) ??
          Promise.reject(new Error("no tab for the new request")),
      );
      expect(tab.querySelector(`.${LOOK[kind].cls}`)?.textContent?.trim()).toBe(
        LOOK[kind].short,
      );
      await editorOf(kind, CREATED[kind]);
    }
  });

  it("ac03_f_cheatsheet_lists_new_request_mqtt_and_soap_once_bound", async () => {
    // The sheet lists commands that have a shortcut; these two have none by default, so bind them.
    const key = (k: string): ShortcutBinding => ({
      key: k,
      code: `Key${k.toUpperCase()}`,
      mod_key: true,
      alt: true,
      shift: true,
    });
    render(CheatSheet, {
      props: {
        overrides: {
          "new-request-mqtt": [key("q")],
          "new-request-soap": [key("o")],
        },
        onclose: () => {},
      },
    });
    const sheet = await waitFor(
      () =>
        document.querySelector<HTMLElement>('[data-testid="cheatsheet"]') ??
        Promise.reject(new Error("no cheatsheet")),
    );
    const listed = Array.from(
      sheet.querySelectorAll<HTMLElement>("[data-shortcut-id]"),
    ).flatMap((el) => (el.dataset.shortcutId ?? "").split(" "));
    // In the Requests group with the other New Request commands (only New request is bound by default).
    expect(
      listed.slice(
        listed.indexOf("new-request-mqtt") - 1,
        listed.indexOf("new-request-mqtt") + 2,
      ),
    ).toEqual(["new-request", "new-request-mqtt", "new-request-soap"]);
  });
});

describe("Request Kind", () => {
  it("ac03_e_sidebar_request_kind_offers_mqtt_and_soap_and_edits_the_kind", async () => {
    await boot();
    for (const kind of KINDS) {
      const { menu } = await openMenu(await row(PING));
      const item = entry(
        menu.items,
        (e) => e.id === `ctx-request-kind-${kind}`,
      );
      expect(item.label).toBe(t(`ctx-request-kind-${kind}`));
      await item.action();
      await waitFor(() =>
        expect(kindEdits().at(-1)).toEqual(
          expect.objectContaining({ id: PING, edit: { Kind: kind } }),
        ),
      );
    }
  });

  it("ac03_f_http_method_popup_offers_mqtt_and_soap_after_socketio_and_edits_the_kind", async () => {
    await boot();
    await openRequest(PING, true);
    const select = await kindPopup();
    expect(optionLabels(select).slice(-3)).toEqual([
      t("request-kind-socketio"),
      t("request-kind-mqtt"),
      t("request-kind-soap"),
    ]);
    await chooseLabel(select, t("request-kind-soap"));
    await waitFor(() =>
      expect(kindEdits()).toEqual([
        expect.objectContaining({ id: PING, edit: { Kind: "soap" } }),
      ]),
    );
  });

  it("ac03_f_graphql_kind_popup_offers_mqtt_and_soap_after_socketio_and_edits_the_kind", async () => {
    await boot();
    await openRequest(COUNTRIES, true);
    const select = await kindPopup();
    expect(optionLabels(select).slice(-3)).toEqual([
      t("request-kind-socketio"),
      t("request-kind-mqtt"),
      t("request-kind-soap"),
    ]);
    await chooseLabel(select, t("request-kind-mqtt"));
    await waitFor(() =>
      expect(kindEdits()).toEqual([
        expect.objectContaining({ id: COUNTRIES, edit: { Kind: "mqtt" } }),
      ]),
    );
  });
});

describe("editor by kind", () => {
  it("ac03_g_mqtt_request_opens_the_realtime_editor", async () => {
    await boot();
    await openRequest(SENSORS, true);
    await realtimeEditor();
  });

  it("ac03_g_soap_request_does_not_open_the_realtime_editor", async () => {
    await boot();
    await openRequest(CONVERTER, true);
    await nonRealtimePane(CONVERTER);
  });
});
