// The gRPC and MCP request kinds in the main window: `kindLook` and the GRPC / MCP badges, every way to
// create one (sidebar `+`, row context menu, palette) or change a request to one (`Request Kind ▸`), and
// the editor each kind opens in the request pane. World: the Fixture GUI of `helpers.ts`.
//
// | Clause      | Tests |
// | AC-03.f     | ac03_f_* |
// | AC-03.g     | ac03_g_* |
// | AC-03.h     | not here: the native `New Request ▸` submenu is [manual] |
// | AC-20, 21   | ac20_editor_*, ac21_editor_* (the editor of each kind in the request pane) |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import {
  menuItem,
  menus,
  openMenu,
  press,
  row,
  tabIds,
  tr,
  type MenuItem,
} from "../harness";
import { openPalette, query, runFromPalette, waitOption } from "../m2/helpers";
import { load } from "../m4r/helpers";
import {
  P,
  arg,
  bootRpc,
  callCount,
  editsOf,
  find,
  lastCall,
  one,
  openRequest,
  settle,
  text,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

function sub(menu: MenuItem): MenuItem[] {
  return (menu.items ?? []).filter((e) => "id" in e) as MenuItem[];
}

/** The action entry labelled `label` in `items`, submenus included. */
function byLabel(items: Json[], label: string): MenuItem | undefined {
  for (const i of items) {
    if (i.label === label && typeof i.action === "function") return i;
    const inner = byLabel(i.items ?? [], label);
    if (inner) return inner;
  }
  return undefined;
}

/** The en label of the new-request entry of `kind` (Fluent `new-menu-request-<kind>`). */
const newLabel = (kind: string) => tr("en", `new-menu-request-${kind}`);

describe("AC-03.g kind looks", () => {
  it("ac03_g_kind_look_maps_grpc_and_mcp_to_m_other", async () => {
    const m = await load<Json>("lib/ui/method.ts");
    expect(m.kindLook("grpc", "POST")).toEqual({
      cls: "m-other",
      short: "GRPC",
    });
    expect(m.kindLook("mcp", "POST")).toEqual({ cls: "m-other", short: "MCP" });
  });

  it("ac03_g_sidebar_rows_show_grpc_and_mcp_badges", async () => {
    await bootRpc();
    expect(text((await row(P.sayHello)).querySelector(".m-other"))).toBe(
      "GRPC",
    );
    expect(text((await row(P.localTools)).querySelector(".m-other"))).toBe(
      "MCP",
    );
  });

  it("ac03_g_row_menu_request_kind_offers_grpc_and_mcp_and_edits_the_kind", async () => {
    await bootRpc();
    const { menu } = await openMenu(await row(P.getJson));
    const items = sub(menuItem(menu, "ctx-request-kind"));
    const ids = items.map((i) => i.id);
    expect(ids).toContain("ctx-request-kind-grpc");
    expect(ids).toContain("ctx-request-kind-mcp");
    await items.find((i) => i.id === "ctx-request-kind-grpc")!.action();
    await waitFor(() => expect(editsOf("Kind")).toEqual(["grpc"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.getJson,
      edit: { Kind: "grpc" },
    });

    const again = await openMenu(await row(P.sayHello));
    await sub(menuItem(again.menu, "ctx-request-kind"))
      .find((i) => i.id === "ctx-request-kind-mcp")!
      .action();
    await waitFor(() => expect(editsOf("Kind")).toEqual(["grpc", "mcp"]));
    expect(lastCall("request_edit")).toEqual({
      id: P.sayHello,
      edit: { Kind: "mcp" },
    });
  });
});

describe("AC-03.f creating gRPC and MCP requests", () => {
  it("ac03_f_plus_menu_offers_grpc_and_mcp_and_creates_them", async () => {
    for (const kind of ["grpc", "mcp"]) {
      cleanup();
      await bootRpc();
      const before = menus.length;
      await fireEvent.click(await find("sidebar-new-request"));
      const plus = await waitFor(() => {
        if (menus.length === before) throw new Error("no + menu");
        return menus[menus.length - 1];
      });
      const items = plus.items as Json[];
      for (const k of ["grpc", "mcp"])
        expect(
          byLabel(items, newLabel(k)),
          `+ menu lacks ${newLabel(k)}`,
        ).toBeDefined();
      await byLabel(items, newLabel(kind))!.action();
      await waitFor(() => expect(callCount("item_create")).toBe(1));
      expect(arg(lastCall("item_create"), "request_kind")).toBe(kind);
      await waitFor(() => expect(tabIds()).toContain(P.created));
    }
  });

  it("ac03_f_row_context_menu_offers_new_grpc_and_mcp", async () => {
    await bootRpc();
    const { menu } = await openMenu(await row(P.rpc));
    const newRequest = sub(menuItem(menu, "ctx-new-request"));
    for (const k of ["grpc", "mcp"])
      expect(
        byLabel(newRequest, newLabel(k)),
        `row menu lacks ${newLabel(k)}`,
      ).toBeDefined();
    await byLabel(newRequest, newLabel("mcp"))!.action();
    await waitFor(() => expect(callCount("item_create")).toBe(1));
    expect(arg(lastCall("item_create"), "request_kind")).toBe("mcp");
  });

  it("ac03_f_palette_runs_new_request_grpc_and_mcp", async () => {
    await bootRpc();
    await openPalette();
    await query(">");
    for (const k of ["grpc", "mcp"]) {
      const el = await waitOption(`new-request-${k}`);
      expect(text(el)).toContain(tr("en", `palette-cmd-new-request-${k}`));
    }
    press("Escape", {}, document.activeElement ?? document.body);
    await settle();
    for (const [i, k] of (["grpc", "mcp"] as const).entries()) {
      await runFromPalette(`new-request-${k}`);
      await waitFor(() => expect(callCount("item_create")).toBe(i + 1));
      expect(arg(lastCall("item_create"), "request_kind")).toBe(k);
      await waitFor(() => expect(tabIds()).toContain(P.created));
    }
  });
});

describe("editors of the new kinds", () => {
  it("ac20_editor_grpc_request_opens_grpc_editor_in_the_request_pane", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    const editor = await find("grpc-editor");
    expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
    expect(one("mcp-editor")).toBeNull();
    expect(one("request-editor")).toBeNull();
  });

  it("ac21_editor_mcp_request_opens_mcp_editor_in_the_request_pane", async () => {
    await bootRpc();
    await openRequest(P.localTools, true);
    const editor = await find("mcp-editor");
    expect(editor.closest('[data-testid="request-pane"]')).not.toBeNull();
    expect(one("grpc-editor")).toBeNull();
    expect(one("request-editor")).toBeNull();
  });
});
