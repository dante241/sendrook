// The load test window before, during and after a run: `Empty` first, Start turning into Stop with
// `running m:ss / m:ss`, the finish line of the toolbar, the five stats cells and the latency chart.

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLang, t, tCode } from "../../i18n";
import { notify } from "../../stores/notify";
import * as fx from "./loadtest-fixtures";

const { byId, all, text, field } = fx;
const start = () => fx.start((el) => fireEvent.click(el));
const body = () => text(document.body);
const FIELDS = ["vus", "rps", "duration", "ramp_up"] as const;

/** Starts a run and finishes it with `report`. */
async function ranWith(report = fx.loadReport()) {
  const id = await start();
  await fx.send(id, fx.completed(report));
  await waitFor(() => expect(byId("loadtest-stats")).not.toBeNull());
  await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
}

beforeEach(() => {
  notify.clear();
  setLang("en");
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, "", "/");
});

describe("load test run", () => {
  it("ac12_a_empty_before_the_first_run_without_stats_or_chart", async () => {
    await fx.openWindow();
    expect(byId("loadtest-empty")).not.toBeNull();
    expect(byId("loadtest-stats")).toBeNull();
    expect(byId("loadtest-chart")).toBeNull();
    const startBtn = byId("loadtest-start")!;
    expect(startBtn.classList.contains("btn")).toBe(true);
    expect(startBtn.classList.contains("def")).toBe(true);
  });

  it("ac12_b_start_becomes_stop_and_a_tick_shows_running_elapsed_of_duration", async () => {
    await fx.openWindow();
    const id = await start();
    await waitFor(() => expect(byId("loadtest-stop")).not.toBeNull());
    expect(byId("loadtest-start")).toBeNull();
    const stop = byId("loadtest-stop")!;
    expect(stop.classList.contains("btn")).toBe(true);
    expect(stop.classList.contains("danger")).toBe(true);
    await fx.send(id, fx.tick(41_000));
    await waitFor(() => expect(body()).toContain("running 0:42 / 2:00"));
    expect(byId("loadtest-empty")).toBeNull();
    expect(byId("loadtest-stats")).not.toBeNull();
    // The chart hooks (role/label, `loadtest-chart`, `loadtest-chart-series`) come from the shared LineChart.
    expect(byId("loadtest-chart")).not.toBeNull();
    expect(all("loadtest-chart-series")).toHaveLength(3);
  });

  it("ac12_c_completed_shows_kind_name_env_finished_time_and_start_again", async () => {
    await fx.openWindow();
    await ranWith();
    expect(body()).toContain("Folder “Orders” · Staging · finished 23:15");
    expect(byId("loadtest-stop")).toBeNull();
    expect(body()).not.toContain("running");
  });

  it("ac12_c_a_cancelled_run_reads_stopped", async () => {
    await fx.openWindow();
    await ranWith(fx.loadReport({ cancelled: true }));
    expect(body()).toContain("stopped 23:15");
    expect(body()).not.toContain("finished 23:15");
  });

  it("ac12_d_setup_fields_are_disabled_while_running", async () => {
    await fx.openWindow();
    for (const f of FIELDS) expect(field(f).disabled).toBe(false);
    const id = await start();
    await waitFor(() => expect(byId("loadtest-stop")).not.toBeNull());
    for (const f of FIELDS) expect(field(f).disabled, f).toBe(true);
    await fx.send(id, fx.completed(fx.loadReport()));
    await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
    for (const f of FIELDS) expect(field(f).disabled, f).toBe(false);
  });

  it("ac12_d_load_start_error_shows_a_card_and_keeps_the_last_results", async () => {
    let refuse = false;
    const error = { code: "load.busy", message: "busy", detail: {} };
    await fx.openWindow(fx.backend(), {
      load_start: () => {
        if (refuse) throw error;
        return null;
      },
    });
    await ranWith();
    refuse = true;
    await start();
    await waitFor(() =>
      expect(text(document.querySelector('[role="alert"]'))).toContain(
        tCode("load.busy"),
      ),
    );
    expect(byId("loadtest-start")).not.toBeNull();
    expect(byId("loadtest-empty")).toBeNull();
    expect(text(byId("loadtest-stats"))).toContain("120 ms");
  });

  it("ac13_a_stats_cells_from_the_totals_with_errors_tinted", async () => {
    await fx.openWindow();
    await ranWith();
    const stats = byId("loadtest-stats")!;
    for (const cell of ["120 ms", "410 ms", "880 ms", "196 /s", "0.4%"])
      expect(text(stats), cell).toContain(cell);
    const tinted = Array.from(stats.querySelectorAll(".err"));
    expect(tinted.some((el) => text(el).includes("0.4%"))).toBe(true);
    const chart = byId("loadtest-chart")!;
    expect(chart.getAttribute("role")).toBe("img");
    expect(chart.getAttribute("aria-label")).toBe(
      t("loadtest-chart-label", { p50: 120, p95: 410, p99: 880 }),
    );
  });

  it("ac13_a_no_errors_no_tint", async () => {
    await fx.openWindow();
    await ranWith(
      fx.loadReport({ totals: { ...fx.TOTALS, errors: 0, error_rate: 0 } }),
    );
    const stats = byId("loadtest-stats")!;
    expect(text(stats)).toContain("0%");
    expect(stats.querySelectorAll(".err")).toHaveLength(0);
  });
});
