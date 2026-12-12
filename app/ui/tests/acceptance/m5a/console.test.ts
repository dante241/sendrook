// Script log lines in the console panel: the `Scripts` kind, lines right after their request
// row as `HH:MM [script] <text>`, warn/error lines counted in Errors, the filter over log
// text and the empty state.
//
// | Clause  | Tests |
// | AC-18.c | ac18_c_kinds_and_scripts_shows_only_script_lines |
// | AC-18.d | ac18_d_all_puts_lines_right_after_their_request |
// | AC-18.e | ac18_e_warn_and_error_lines_count_in_errors |
// | AC-18.f | ac18_f_filter_matches_log_text |
// | AC-18.g | ac18_g_no_logs_scripts_is_empty |

import { fireEvent, waitFor } from "@testing-library/svelte";
import { describe, expect, it } from "vitest";
import { byTestId, consoleEntry, one, tr, type Json } from "../harness";
import { find, text } from "../m4r/helpers";
import {
  before,
  clock,
  openScriptConsole,
  scriptEntry,
  scriptLog,
} from "./helpers";

const ECHO = "01HXACCEPTX0000000000000X1";
const PLAIN = "01HXACCEPTX0000000000000X2";
const NOISY = "01HXACCEPTX0000000000000X3";

const LOG = scriptLog('lastUser = "Sendrook"');

/** Newest first: `Echo user` with one log line, then a request without scripts. */
function entries(): Json[] {
  return [
    scriptEntry(ECHO, [LOG]),
    consoleEntry(PLAIN, { started_unix_ms: 1_699_999_990_000 }),
  ];
}

const lines = () => byTestId("console-script-line");
const rows = () => byTestId("console-row");
const rowOf = (id: string) => rows().find((r) => r.dataset.executionId === id);

function kinds(panel: HTMLElement): HTMLButtonElement[] {
  const seg = one("console-filter-kind", panel)!;
  return Array.from(seg.querySelectorAll("button"));
}

describe("script logs in the console", () => {
  it("ac18_c_kinds_and_scripts_shows_only_script_lines", async () => {
    const panel = await openScriptConsole(entries());
    await waitFor(() =>
      expect(kinds(panel).map((b) => text(b).replace(/\s*\d+$/, ""))).toEqual([
        "All",
        "Requests",
        "Scripts",
        "Errors",
      ]),
    );
    const scripts = await find("console-kind-scripts", panel);
    expect(text(scripts)).toContain(tr("en", "console-kind-scripts"));
    await fireEvent.click(scripts);
    await waitFor(() => expect(lines()).toHaveLength(1));
    expect(rows()).toHaveLength(0);
    expect(text(lines()[0])).toContain(
      `${tr("en", "console-script-tag")} lastUser = "Sendrook"`,
    );
  });

  it("ac18_d_all_puts_lines_right_after_their_request", async () => {
    await openScriptConsole(entries());
    await waitFor(() => expect(lines()).toHaveLength(1));
    const line = lines()[0];
    const echo = rowOf(ECHO)!;
    const plain = rowOf(PLAIN)!;
    expect(before(echo, line)).toBe(true);
    expect(before(line, plain)).toBe(true);
    expect(text(line)).toBe(
      `${clock(entries()[0], LOG)} [script] lastUser = "Sendrook"`,
    );
    expect(line.dataset.level).toBe("log");
  });

  it("ac18_e_warn_and_error_lines_count_in_errors", async () => {
    const list = [
      scriptEntry(NOISY, [
        scriptLog("careful", "warn"),
        scriptLog("broken", "error"),
      ]),
      consoleEntry(PLAIN),
    ];
    const panel = await openScriptConsole(list);
    await waitFor(() =>
      expect(lines().map((l) => l.dataset.level)).toEqual(["warn", "error"]),
    );
    const errors = kinds(panel)[3];
    await waitFor(() => expect(text(errors)).toMatch(/\d/));
    expect(Number(text(errors).match(/\d+/)![0])).toBeGreaterThan(0);
    await fireEvent.click(errors);
    await waitFor(() => expect(rowOf(NOISY)).toBeDefined());
    await waitFor(() => expect(rowOf(PLAIN)).toBeUndefined());
  });

  it("ac18_f_filter_matches_log_text", async () => {
    const panel = await openScriptConsole(entries());
    await waitFor(() => expect(rows()).toHaveLength(2));
    const search = await find("console-search", panel);
    const input = (
      search instanceof HTMLInputElement
        ? search
        : search.querySelector("input")
    )!;
    await fireEvent.input(input, { target: { value: "Sendrook" } });
    await waitFor(() =>
      expect(rows().map((r) => r.dataset.executionId)).toEqual([ECHO]),
    );
    expect(lines()).toHaveLength(1);
  });

  it("ac18_g_no_logs_scripts_is_empty", async () => {
    const panel = await openScriptConsole([consoleEntry(PLAIN)]);
    await waitFor(() => expect(rows()).toHaveLength(1));
    await fireEvent.click(await find("console-kind-scripts", panel));
    await find("console-empty", panel);
    expect(lines()).toHaveLength(0);
  });
});
