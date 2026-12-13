// The load run of `stores/loadtest.ts` driven through the window: listen on `load://<run_id>` first,
// then `load_start` with the same id, fold `LoadProgress`, `load_cancel` on Stop, and a run that
// ended (or a newer run) is no longer heard.

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLang, tCode } from "../i18n";
import { notify } from "./notify";
import { calls, listenerTargets } from "../../test/ipc-mock";
import * as fx from "../components/loadtest/loadtest-fixtures";

const { byId, text } = fx;
const start = () => fx.start((el) => fireEvent.click(el));
const alertText = () => text(document.querySelector('[role="alert"]'));

beforeEach(() => {
  notify.clear();
  setLang("en");
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, "", "/");
});

describe("load run store", () => {
  it("ac12_b_listens_on_the_load_channel_before_load_start_with_the_same_run_id", async () => {
    const heard: number[] = [];
    await fx.openWindow(fx.backend(), {
      load_start: ({ runId }) => (
        heard.push(listenerTargets(`load://${runId}`).length),
        null
      ),
    });
    const id = await start();
    expect(id).toEqual(expect.any(String));
    expect(id.length).toBeGreaterThan(0);
    expect(heard).toEqual([expect.any(Number)]);
    expect(heard[0]).toBeGreaterThan(0);
  });

  it("ac12_b_load_start_sends_the_window_target_and_the_setup_spec", async () => {
    await fx.openWindow();
    await start();
    const { target, spec } = calls("load_start")[0] as {
      target: unknown;
      spec: Record<string, unknown>;
    };
    expect(target).toEqual({ kind: "item", id: fx.ORDERS });
    expect(spec).toMatchObject({
      vus: "10",
      rps: "",
      duration: "30s",
      ramp_up: "0s",
    });
    expect([fx.STAGING, "Staging"]).toContain(spec.environment);
  });

  it("ac12_c_stop_calls_load_cancel_once_and_never_starts_again", async () => {
    await fx.openWindow();
    await start();
    await waitFor(() => expect(byId("loadtest-stop")).not.toBeNull());
    await fireEvent.click(byId("loadtest-stop")!);
    await waitFor(() => expect(calls("load_cancel")).toHaveLength(1));
    await fx.settle();
    expect(calls("load_cancel")).toHaveLength(1);
    expect(calls("load_start")).toHaveLength(1);
  });

  it("ac12_c_completed_ends_the_run_and_stops_listening", async () => {
    await fx.openWindow();
    const id = await start();
    await fx.send(id, fx.tick(41_000));
    await fx.send(id, fx.completed(fx.loadReport()));
    await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
    expect(byId("loadtest-stop")).toBeNull();
    expect(listenerTargets(`load://${id}`)).toHaveLength(0);
    // A late tick of the finished run changes nothing.
    await fx.send(id, fx.tick(60_000));
    await fx.settle();
    expect(byId("loadtest-stop")).toBeNull();
    expect(text(document.body)).toContain("finished");
  });

  it("ac12_c_a_new_run_has_a_fresh_run_id_and_the_old_channel_is_not_heard", async () => {
    await fx.openWindow();
    const first = await start();
    await fx.send(first, fx.completed(fx.loadReport()));
    await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
    const second = await start();
    expect(second).not.toBe(first);
    expect(listenerTargets(`load://${first}`)).toHaveLength(0);
    expect(listenerTargets(`load://${second}`).length).toBeGreaterThan(0);
    await fx.send(first, fx.completed(fx.loadReport({ cancelled: true })));
    await fx.settle();
    expect(byId("loadtest-stop")).not.toBeNull();
    expect(text(document.body)).toContain("running");
  });

  it("ac12_d_failed_progress_shows_an_error_card_and_returns_to_start", async () => {
    await fx.openWindow();
    const id = await start();
    await waitFor(() => expect(byId("loadtest-stop")).not.toBeNull());
    const error = { code: "load.busy", message: "busy", detail: {} };
    await fx.send(id, { Failed: error });
    await waitFor(() => expect(byId("loadtest-start")).not.toBeNull());
    expect(byId("loadtest-stop")).toBeNull();
    await waitFor(() => expect(alertText()).toContain(tCode("load.busy")));
    expect(listenerTargets(`load://${id}`)).toHaveLength(0);
  });

  it("ac12_d_refused_load_start_stops_listening_and_shows_the_error", async () => {
    const error = {
      code: "load.cap_exceeded",
      message: "cap",
      detail: { field: "vus", max: "100" },
    };
    await fx.openWindow(fx.backend(), {
      load_start: () => {
        throw error;
      },
    });
    const id = await start();
    await waitFor(() =>
      expect(alertText()).toContain(tCode("load.cap_exceeded", error.detail)),
    );
    expect(byId("loadtest-start")).not.toBeNull();
    expect(byId("loadtest-stop")).toBeNull();
    expect(listenerTargets(`load://${id}`)).toHaveLength(0);
  });
});
