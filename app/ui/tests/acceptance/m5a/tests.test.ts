// The response `Tests` tab: always after Timeline, `passed/total` count, the results table
// (status, test, source, time), failures with their reason, the empty and skipped states,
// and the same tab on a response opened from history.
//
// | Clause  | Tests |
// | AC-17.d | ac17_d_history_response_shows_tests_3_of_3 |
// | AC-21.a | ac21_a_tests_tab_always_after_timeline_with_count |
// | AC-21.b | ac21_b_failure_count_row_dot_and_reason |
// | AC-21.c | ac21_c_columns_and_source |
// | AC-21.d | ac21_d_time_in_ms_with_one_decimal_per_locale |
// | AC-21.e | ac21_e_no_tests_no_count_and_empty_state |
// | AC-21.f | ac21_f_skipped_untrusted_line_above_the_table |
// | AC-21.g | ac21_g_selected_tests_tab_uses_the_selected_style |

import { fireEvent, waitFor } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";
import {
  byTestId,
  one,
  showResponse,
  tr,
  userSettings,
  type Json,
} from "../harness";
import {
  H,
  bootHistory,
  select,
  storedView,
  store,
  summary,
} from "../m4b/helpers";
import { bootShop, click, find, text, uiSources } from "../m4r/helpers";
import {
  ID,
  before,
  echoTests,
  missingTests,
  on,
  testResult,
  testsView,
  warning,
} from "./helpers";

async function responded(
  view: Json,
  settings: Json = userSettings({ onboarding_seen: true }),
): Promise<HTMLElement> {
  await bootShop({ settings });
  await showResponse(ID.list, view);
  return find("resp-tab-tests");
}

async function testsPanel(view: Json, settings?: Json): Promise<HTMLElement> {
  await fireEvent.click(await responded(view, settings));
  return find("tests-panel");
}

const rows = (root: ParentNode = document) =>
  byTestId("tests-row", root as HTMLElement);

describe("tests tab", () => {
  it("ac21_a_tests_tab_always_after_timeline_with_count", async () => {
    const tab = await responded(testsView(echoTests()));
    const bar = await find("response-tabs");
    const ids = Array.from(
      bar.querySelectorAll('[data-testid^="resp-tab-"]'),
    ).map((e) => e.getAttribute("data-testid"));
    expect(ids.slice(-2)).toEqual(["resp-tab-timeline", "resp-tab-tests"]);
    expect(text(tab)).toContain(tr("en", "viewer-section-tests"));
    expect(text(tab)).toContain("3/3");
  });

  it("ac21_b_failure_count_row_dot_and_reason", async () => {
    const tab = await responded(
      testsView(missingTests(), { status: 404, reason: "Not Found" }),
    );
    expect(text(tab)).toContain("1/2");
    await fireEvent.click(tab);
    const panel = await find("tests-panel");
    const all = rows(panel);
    expect(all.map((r) => r.dataset.passed)).toEqual(["true", "false"]);
    const failed = all[1];
    expect(text(failed)).toContain("found");
    expect(text(one("tests-row-error", failed))).toBe(
      "expected response to have status code 200 but got 404",
    );
    expect(one("tests-row-error", all[0])).toBeNull();
    // The failure colour comes from the error token, not a literal colour.
    const css = uiSources("src/lib/components/viewer", /TestsPanel\.svelte$/)
      .map(([, s]) => s)
      .join("\n");
    expect(css).toMatch(/var\(--err\b/);
  });

  it("ac21_c_columns_and_source", async () => {
    const panel = await testsPanel(
      testsView([
        testResult("Status == 200", true, {
          source: "assertion",
          elapsed_us: 100,
        }),
        testResult("echoes name", true),
      ]),
    );
    const head = text(panel);
    for (const key of ["tests-col-test", "tests-col-source", "tests-col-time"])
      expect(head).toContain(tr("en", key));
    const [assertion, script] = rows(panel);
    expect(assertion.dataset.source).toBe("assertion");
    expect(text(assertion)).toContain(tr("en", "tests-source-assertion"));
    expect(script.dataset.source).toBe("script");
    expect(text(script)).toContain(tr("en", "tests-source-script"));
    expect(tr("en", "tests-source-script")).toBe("Script");
    expect(tr("en", "tests-source-assertion")).toBe("Assertion");
  });

  it("ac21_d_time_in_ms_with_one_decimal_per_locale", async () => {
    const en = await testsPanel(
      testsView([testResult("echoes name", true, { elapsed_us: 400 })]),
    );
    expect(text(rows(en)[0])).toContain("0.4 ms");

    const vi = await testsPanel(
      testsView([testResult("echoes name", true, { elapsed_us: 400 })]),
      userSettings({ onboarding_seen: true, language: "vi" }),
    );
    expect(text(rows(vi)[0])).toContain("0,4 ms");
  });

  it("ac21_e_no_tests_no_count_and_empty_state", async () => {
    const tab = await responded(testsView([]));
    expect(text(tab)).toContain(tr("en", "viewer-section-tests"));
    expect(text(tab)).not.toMatch(/\d+\s*\/\s*\d+/);
    await fireEvent.click(tab);
    const panel = await find("tests-panel");
    expect(one("tests-empty", panel)).not.toBeNull();
    expect(rows(panel)).toHaveLength(0);
  });

  it("ac21_f_skipped_untrusted_line_above_the_table", async () => {
    const panel = await testsPanel(
      testsView([], {
        warnings: [warning("script.skipped_untrusted", { count: "5" })],
      }),
    );
    const skipped = await find("tests-skipped", panel);
    expect(text(skipped)).toContain(tr("en", "tests-skipped", { count: 5 }));
    const below =
      one("tests-empty", panel) ??
      rows(panel)[0] ??
      panel.querySelector('table, [role="table"], [role="grid"]');
    if (below) expect(before(skipped, below)).toBe(true);

    const none = await testsPanel(testsView(echoTests()));
    expect(one("tests-skipped", none)).toBeNull();
  });

  it("ac21_g_selected_tests_tab_uses_the_selected_style", async () => {
    const tab = await responded(testsView(echoTests()));
    await click("resp-tab-body");
    const body = one("resp-tab-body")!;
    await waitFor(() => expect(on(body)).toBe(true));
    const selectedClass = body.className;
    await fireEvent.click(tab);
    await waitFor(() => expect(on(tab)).toBe(true));
    expect(on(one("resp-tab-body"))).toBe(false);
    expect(tab.className).toBe(selectedClass);
  });
});

describe("tests from history", () => {
  it("ac17_d_history_response_shows_tests_3_of_3", async () => {
    const s = store();
    await bootHistory(s, {
      handlers: {
        history_view: (a: Json) => {
          const e = s.entries.find((x) => x.id === a.id) ?? summary(a.id);
          return { ...storedView(e), tests: echoTests(), script_logs: [] };
        },
      },
    });
    await select(H.login);
    await find("response-viewer");
    const tab = await find("resp-tab-tests");
    await waitFor(() => expect(text(tab)).toContain("3/3"));
    await fireEvent.click(tab);
    expect(rows(await find("tests-panel"))).toHaveLength(3);
  });
});
