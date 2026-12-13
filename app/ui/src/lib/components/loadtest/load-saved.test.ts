// Saved load tests in the sidebar: `load_test_list` rows, choosing one fills the setup and the title,
// Save… names the current setup through a sheet, Delete from the row's context menu, and the list
// follows `settings://changed`.

import {
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLang } from "../../i18n";
import { setMenuBackend, type MenuEntry } from "../../native-menu";
import { notify } from "../../stores/notify";
import { calls, emitEvent } from "../../../test/ipc-mock";
import { userSettings } from "../../../test/app-backend";
import * as fx from "./loadtest-fixtures";

const { byId, text, field } = fx;
const FIELDS = ["vus", "rps", "duration", "ramp_up"] as const;
const tests = () => byId("loadtest-sidebar-tests")!;
const rowOf = (name: string) => within(tests()).getByText(name);

/** Elements outside the "Load tests" list whose whole text is `name` (the toolbar title). */
const titled = (name: string) =>
  Array.from(document.querySelectorAll<HTMLElement>("body *")).filter(
    (el) =>
      !tests().contains(el) && el.children.length === 0 && text(el) === name,
  );

beforeEach(() => {
  notify.clear();
  setLang("en");
});

afterEach(() => {
  setMenuBackend(null);
  cleanup();
  window.history.replaceState(null, "", "/");
});

describe("saved load tests", () => {
  it("ac11_a_the_list_comes_from_load_test_list", async () => {
    await fx.openWindow();
    await waitFor(() => expect(text(tests())).toContain("Checkout spike"));
    expect(text(tests())).toContain("Login soak");
    expect(calls("load_test_list").length).toBeGreaterThan(0);
  });

  it("ac11_a_choosing_spike_fills_the_setup_environment_and_title", async () => {
    await fx.openWindow();
    await waitFor(() => expect(text(tests())).toContain("Checkout spike"));
    expect(titled("Checkout spike")).toHaveLength(0);
    await fireEvent.click(rowOf("Checkout spike"));
    await waitFor(() =>
      expect(FIELDS.map((f) => field(f).value)).toEqual([
        "50",
        "200",
        "2m",
        "30s",
      ]),
    );
    const env = screen.getByRole("combobox", {
      name: "Environment",
    }) as HTMLSelectElement;
    expect(text(env.selectedOptions[0])).toBe("Staging");
    await waitFor(() =>
      expect(titled("Checkout spike").length).toBeGreaterThan(0),
    );
  });

  it("ac11_e_save_names_the_setup_in_a_sheet_and_calls_load_test_save", async () => {
    await fx.openWindow();
    await fireEvent.click(screen.getByRole("button", { name: "Save…" }));
    const sheet = await screen.findByRole("dialog");
    await fireEvent.input(within(sheet).getByRole("textbox"), {
      target: { value: "Night soak" },
    });
    await fireEvent.click(within(sheet).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(calls("load_test_save")).toHaveLength(1));
    const { test } = calls("load_test_save")[0] as {
      test: { name: string; target: unknown; spec: Record<string, unknown> };
    };
    expect(test.name).toBe("Night soak");
    expect(test.target).toEqual({ kind: "item", id: fx.ORDERS });
    expect(test.spec).toMatchObject({
      vus: "10",
      rps: "",
      duration: "30s",
      ramp_up: "0s",
    });
    expect([fx.STAGING, "Staging"]).toContain(test.spec.environment);
  });

  it("ac11_e_the_save_sheet_is_not_inside_the_sidebar", async () => {
    // The sidebar's backdrop filter makes it the containing block of a fixed overlay inside it, which
    // would confine the sheet to the sidebar instead of covering the window.
    await fx.openWindow();
    await fireEvent.click(screen.getByRole("button", { name: "Save…" }));
    const sheet = await screen.findByRole("dialog");
    expect(document.querySelector("aside.side")).not.toBeNull();
    expect(sheet.closest("aside.side")).toBeNull();
  });

  it("ac11_e_delete_from_the_row_context_menu_calls_load_test_delete", async () => {
    let opened: MenuEntry[] = [];
    setMenuBackend(async (items) => void (opened = items));
    await fx.openWindow();
    await waitFor(() => expect(text(tests())).toContain("Login soak"));
    await fireEvent.contextMenu(rowOf("Login soak"));
    await waitFor(() => expect(opened.length).toBeGreaterThan(0));
    const remove = opened.find(
      (e): e is Extract<MenuEntry, { action: unknown }> =>
        "action" in e && e.label === "Delete",
    );
    expect(remove).toBeDefined();
    await remove!.action();
    await waitFor(() =>
      expect(calls("load_test_delete")).toEqual([{ id: fx.SOAK }]),
    );
  });

  it("ac11_e_the_list_follows_settings_changed", async () => {
    const b = fx.backend();
    await fx.openWindow(b);
    await waitFor(() => expect(text(tests())).toContain("Login soak"));
    b.tests = [
      structuredClone(fx.SPIKE_TEST),
      {
        ...structuredClone(fx.SOAK_TEST),
        id: "01HXLOAD00000000000000NEW0",
        name: "Night soak",
      },
    ];
    await emitEvent("settings://changed", {
      settings: userSettings("en"),
      revision: 5,
    });
    await waitFor(() => expect(text(tests())).toContain("Night soak"));
    expect(text(tests())).not.toContain("Login soak");
    expect(text(tests())).toContain("Checkout spike");
  });
});
