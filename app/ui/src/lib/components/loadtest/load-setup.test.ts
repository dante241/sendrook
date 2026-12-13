// The setup bar of the load test window: four mono fields with their defaults, the Environment
// pop-up, `load_check` after 300 ms of quiet, a field error drawn on its own field and the remote
// target warning; the labels follow the UI language.

import { cleanup, fireEvent, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLang, t, tCode } from "../../i18n";
import { notify } from "../../stores/notify";
import { calls } from "../../../test/ipc-mock";
import * as fx from "./loadtest-fixtures";

const { byId, text, field } = fx;
const FIELDS = ["vus", "rps", "duration", "ramp_up"] as const;
type Spec = {
  vus: string;
  rps: string;
  duration: string;
  ramp_up: string;
  environment: string | null;
};

const envSelect = () =>
  screen.getByRole("combobox", { name: "Environment" }) as HTMLSelectElement;
const help = (el: HTMLInputElement) =>
  el.closest(".field")?.querySelector(".help") ?? null;

async function type(name: (typeof FIELDS)[number], value: string) {
  await fireEvent.input(field(name), { target: { value } });
}

async function pickEnv(label: string) {
  const opt = Array.from(envSelect().options).find((o) => text(o) === label)!;
  await fireEvent.change(envSelect(), { target: { value: opt.value } });
}

/** `load_check` refusing `vus 101` and an unreadable duration, warning on the env `Remote`. */
const checking = {
  load_check: ({ spec }: { spec: Spec }) => {
    if (spec.vus === "101")
      throw {
        code: "load.cap_exceeded",
        message: "cap",
        detail: { field: "vus", max: "100" },
      };
    if (spec.duration === "soon")
      throw {
        code: "load.invalid",
        message: "bad",
        detail: { field: "duration" },
      };
    const remote =
      spec.environment === fx.REMOTE || spec.environment === "Remote";
    const warnings = remote
      ? [
          {
            code: "load.remote_target",
            args: { host: "sendrook-remote.invalid" },
            message: "remote",
          },
        ]
      : [];
    return {
      target: { kind: "folder", id: fx.ORDERS, name: "Orders" },
      requests: [],
      warnings,
    };
  },
};

beforeEach(() => {
  notify.clear();
  setLang("en");
});

afterEach(() => {
  cleanup();
  window.history.replaceState(null, "", "/");
});

describe("load test setup", () => {
  it("ac11_a_defaults_mono_fields_and_the_chosen_environment", async () => {
    await fx.openWindow();
    expect(FIELDS.map((f) => field(f).value)).toEqual(["10", "", "30s", "0s"]);
    for (const f of FIELDS)
      expect(field(f).classList.contains("mono"), f).toBe(true);
    const labels = Array.from(envSelect().options).map((o) => text(o));
    expect(labels).toHaveLength(4);
    expect(labels).toEqual(
      expect.arrayContaining([
        "No environment",
        "Staging",
        "Production",
        "Remote",
      ]),
    );
    await waitFor(() =>
      expect(text(envSelect().selectedOptions[0])).toBe("Staging"),
    );
  });

  it("ac11_a_load_check_gets_the_target_and_the_setup", async () => {
    await fx.openWindow();
    await waitFor(() => expect(calls("load_check").length).toBeGreaterThan(0));
    const { target, spec } = calls("load_check").at(-1) as {
      target: unknown;
      spec: Spec;
    };
    expect(target).toEqual({ kind: "item", id: fx.ORDERS });
    expect(spec).toMatchObject({
      vus: "10",
      rps: "",
      duration: "30s",
      ramp_up: "0s",
    });
  });

  it("ac11_b_a_cap_error_marks_only_its_field_with_the_translated_help", async () => {
    await fx.openWindow(fx.backend(), checking);
    await type("vus", "101");
    await waitFor(() =>
      expect(field("vus").classList.contains("err")).toBe(true),
    );
    expect(text(help(field("vus")))).toBe(
      tCode("load.cap_exceeded", { field: "vus", max: "100" }),
    );
    for (const f of ["rps", "duration", "ramp_up"] as const)
      expect(field(f).classList.contains("err"), f).toBe(false);
    await type("vus", "50");
    await waitFor(() =>
      expect(field("vus").classList.contains("err")).toBe(false),
    );
  });

  it("ac11_b_a_duration_error_clears_once_fixed", async () => {
    await fx.openWindow(fx.backend(), checking);
    await type("duration", "soon");
    await waitFor(() =>
      expect(field("duration").classList.contains("err")).toBe(true),
    );
    expect(text(help(field("duration")))).toBe(
      tCode("load.invalid", { field: "duration" }),
    );
    expect(field("vus").classList.contains("err")).toBe(false);
    await type("duration", "2m");
    await waitFor(() =>
      expect(field("duration").classList.contains("err")).toBe(false),
    );
  });

  it("ac11_c_remote_environment_shows_the_warning_staging_does_not", async () => {
    await fx.openWindow(fx.backend(), checking);
    await waitFor(() => expect(calls("load_check").length).toBeGreaterThan(0));
    await fx.settle(350);
    expect(byId("loadtest-remote")).toBeNull();
    await pickEnv("Remote");
    await waitFor(() => expect(byId("loadtest-remote")).not.toBeNull());
    const badge = byId("loadtest-remote")!;
    expect(badge.classList.contains("st")).toBe(true);
    expect(badge.classList.contains("warn")).toBe(true);
    expect(text(badge)).toBe("Target is not localhost");
    await pickEnv("Staging");
    await waitFor(() => expect(byId("loadtest-remote")).toBeNull());
  });

  it("ac11_d_quick_edits_make_one_load_check_after_300_ms", async () => {
    await fx.openWindow();
    await fx.settle(400);
    const before = calls("load_check").length;
    await type("vus", "2");
    await type("vus", "20");
    await type("rps", "5");
    await type("rps", "50");
    await fx.settle(150);
    expect(calls("load_check")).toHaveLength(before);
    await fx.settle(350);
    expect(calls("load_check")).toHaveLength(before + 1);
    expect((calls("load_check").at(-1) as { spec: Spec }).spec).toMatchObject({
      vus: "20",
      rps: "50",
    });
  });

  it("ac20_d_labels_follow_the_vietnamese_language", async () => {
    setLang("en");
    const english = t("loadtest-setup-vus");
    setLang("vi");
    const vietnamese = t("loadtest-setup-vus");
    expect(vietnamese).not.toBe(english);
    await fx.openWindow(fx.backend(), {}, "vi");
    await waitFor(() => expect(text(document.body)).toContain(vietnamese));
    expect(text(document.body)).not.toContain(english);
  });
});
