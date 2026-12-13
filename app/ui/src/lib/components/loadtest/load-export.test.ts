// Export ▾ of a finished load test (HTML report / JSON results through a save box named by
// `load_report_name`) and the sidebar's Reports list opened through `load_report_open`.

import { cleanup, fireEvent, waitFor, within } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLang } from "../../i18n";
import { notify } from "../../stores/notify";
import { calls } from "../../../test/ipc-mock";
import * as fx from "./loadtest-fixtures";

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

const { byId, text } = fx;
const exportItems = () =>
  Array.from(
    document.querySelectorAll<HTMLElement>('[data-testid^="loadtest-export-"]'),
  );

/** Opens the window, runs to completion and opens Export ▾. */
async function finishedAndMenu() {
  await fx.openWindow();
  const id = await fx.start((el) => fireEvent.click(el));
  await fx.send(id, fx.completed(fx.loadReport()));
  await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
  await fireEvent.click(byId("loadtest-export")!);
  await waitFor(() => expect(exportItems().length).toBeGreaterThan(0));
}

async function pick(kind: "html" | "json") {
  await finishedAndMenu();
  await fireEvent.click(byId(`loadtest-export-${kind}`)!);
}

beforeEach(() => {
  dialog.save.mockReset();
  notify.clear();
  setLang("en");
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, "", "/");
});

describe("load test export", () => {
  it("ac10_f_export_menu_has_exactly_html_and_json", async () => {
    await finishedAndMenu();
    expect(exportItems().map((el) => el.dataset.testid)).toEqual([
      "loadtest-export-html",
      "loadtest-export-json",
    ]);
    expect(text(byId("loadtest-export-html"))).toBe("HTML report");
    expect(text(byId("loadtest-export-json"))).toBe("JSON results");
  });

  it("ac10_f_html_asks_the_name_saves_with_an_html_filter_then_exports", async () => {
    dialog.save.mockResolvedValue("/tmp/out/spike.html");
    await pick("html");
    await waitFor(() => expect(calls("load_export")).toHaveLength(1));
    expect(calls("load_report_name")).toEqual([{ kind: "html" }]);
    const opts = dialog.save.mock.calls[0][0];
    expect(JSON.stringify(opts)).toContain("orders-load-20261212-231504.html");
    expect(opts.filters[0].extensions).toEqual(["html"]);
    expect(calls("load_export")).toEqual([
      { kind: "html", path: "/tmp/out/spike.html" },
    ]);
  });

  it("ac10_f_json_asks_the_name_saves_with_a_json_filter_then_exports", async () => {
    dialog.save.mockResolvedValue("/tmp/out/spike.json");
    await pick("json");
    await waitFor(() => expect(calls("load_export")).toHaveLength(1));
    expect(calls("load_report_name")).toEqual([{ kind: "json" }]);
    const opts = dialog.save.mock.calls[0][0];
    expect(JSON.stringify(opts)).toContain("orders-load-20261212-231504.json");
    expect(opts.filters[0].extensions).toEqual(["json"]);
    expect(calls("load_export")).toEqual([
      { kind: "json", path: "/tmp/out/spike.json" },
    ]);
  });

  it("ac10_f_a_cancelled_save_box_does_not_export", async () => {
    dialog.save.mockResolvedValue(null);
    await pick("html");
    await waitFor(() => expect(dialog.save).toHaveBeenCalledTimes(1));
    await fx.settle();
    expect(calls("load_export")).toHaveLength(0);
  });

  it("ac10_reports_lists_load_report_list_and_opens_a_report", async () => {
    const report = {
      name: "run-2026-12-08.html",
      modified_unix_ms: fx.FINISHED_AT,
      size: 48_213,
    };
    await fx.openWindow(fx.backend(), { load_report_list: () => [report] });
    const reports = byId("loadtest-sidebar-reports")!;
    await waitFor(() => expect(text(reports)).toContain("run-2026-12-08.html"));
    await fireEvent.click(within(reports).getByText("run-2026-12-08.html"));
    await waitFor(() =>
      expect(calls("load_report_open")).toEqual([
        { name: "run-2026-12-08.html" },
      ]),
    );
  });
});
