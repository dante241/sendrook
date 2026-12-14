// The Socket.IO request kind in the main window: `kindLook` and the SIO badge, every way to create one
// (sidebar `+`, row context menu, palette) or change a request to one (`Request Kind ▸`), and the editor
// it opens in the request pane. World: the Fixture GUI of `helpers.ts`.
//
// | Clause      | Tests |
// | AC-03.f     | ac03_f_* |
// | AC-03.g     | ac03_g_* |
// | AC-03.h     | not here: the native `New Request ▸` submenu is [manual] |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import {
  menuItem,
  menus,
  openMenu,
  press,
  row,
  tabIds,
  type MenuItem,
} from "../harness";
import { openPalette, query, runFromPalette, waitOption } from "../m2/helpers";
import { load } from "../m4r/helpers";
import {
  arg,
  callCount,
  find,
  lastCall,
  one,
  openRequest,
  settle,
  text,
  tr,
} from "../m7a/helpers";
import { P, S, bootDialects, editsOf, type Json } from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

function sub(menu: MenuItem): MenuItem[] {
  return (menu.items ?? []).filter((e) => "id" in e) as MenuItem[];
}

/** The action entry with id `id` or label `label` in `items`, submenus included. */
function entry(items: Json[], id: string, label: string): MenuItem | undefined {
  for (const i of items) {
    if ((i.id === id || i.label === label) && typeof i.action === "function")
      return i;
    const inner = entry(i.items ?? [], id, label);
    if (inner) return inner;
  }
  return undefined;
}

const NEW_ID = "new-menu-request-socketio";
const newLabel = () => tr("en", NEW_ID);

async function createdOpensRealtimeEditor(): Promise<void> {
  await waitFor(() => expect(callCount("item_create")).toBe(1));
  expect(arg(lastCall("item_create"), "request_kind")).toBe("socketio");
  await waitFor(() => expect(tabIds()).toContain(P.created));
  await find("realtime-editor");
}

describe("AC-03.g kind look", () => {
  it("ac03_g_kind_look_maps_socketio_to_m_stream_sio", async () => {
    const m = await load<Json>("lib/ui/method.ts");
    expect(m.kindLook("socketio", "GET")).toEqual({
      cls: "m-stream",
      short: "SIO",
    });
  });

  it("ac03_g_sidebar_row_shows_the_sio_badge_with_the_kind_title", async () => {
    await bootDialects();
    const badge = (await row(S.sio)).querySelector(".m-stream");
    expect(text(badge)).toBe("SIO");
    expect(badge!.getAttribute("title")).toBe(
      tr("en", "request-kind-socketio"),
    );
  });

  it("ac03_g_row_menu_request_kind_offers_socketio_and_edits_the_kind", async () => {
    await bootDialects();
    const { menu } = await openMenu(await row(P.getJson));
    const items = sub(menuItem(menu, "ctx-request-kind"));
    const sio = items.find((i) => i.id === "ctx-request-kind-socketio");
    expect(sio, items.map((i) => i.id).join(", ")).toBeDefined();
    expect(sio!.label).toBe(tr("en", "ctx-request-kind-socketio"));
    await sio!.action();
    await waitFor(() => expect(editsOf("Kind")).toEqual(["socketio"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.getJson,
      edit: { Kind: "socketio" },
    });
  });
});

describe("AC-03.f creating Socket.IO requests", () => {
  it("ac03_f_plus_menu_offers_socketio_and_creates_it", async () => {
    await bootDialects();
    const before = menus.length;
    await fireEvent.click(await find("sidebar-new-request"));
    const plus = await waitFor(() => {
      if (menus.length === before) throw new Error("no + menu");
      return menus[menus.length - 1];
    });
    const item = entry(plus.items as Json[], NEW_ID, newLabel());
    expect(item, `+ menu lacks ${newLabel()}`).toBeDefined();
    await item!.action();
    await createdOpensRealtimeEditor();
  });

  it("ac03_f_row_context_menu_offers_new_socketio", async () => {
    await bootDialects();
    const { menu } = await openMenu(await row(P.protocols));
    const newRequest = sub(menuItem(menu, "ctx-new-request"));
    const item = entry(newRequest, NEW_ID, newLabel());
    expect(item, `row menu lacks ${newLabel()}`).toBeDefined();
    await item!.action();
    await createdOpensRealtimeEditor();
  });

  it("ac03_f_palette_runs_new_request_socketio", async () => {
    await bootDialects();
    await openPalette();
    await query(">");
    const el = await waitOption("new-request-socketio");
    expect(text(el)).toContain(tr("en", "palette-cmd-new-request-socketio"));
    press("Escape", {}, document.activeElement ?? document.body);
    await settle();
    await runFromPalette("new-request-socketio");
    await createdOpensRealtimeEditor();
  });

  it("ac03_f_socketio_request_opens_the_realtime_editor_in_the_request_pane", async () => {
    await bootDialects();
    await openRequest(S.sio, true);
    const editor = await find("realtime-editor");
    expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
    expect(one("request-editor")).toBeNull();
  });
});
