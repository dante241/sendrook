// The MCP editor of `Local tools` (Fixture GUI): the transport switch, Connect / Restart / Disconnect over
// `session://<tab>` events, the status pill and capability counts, the tool filter, the `SchemaForm` built
// from `schema_json`, Call Tool with its arguments, the destructive-tool confirmation, the Result block,
// the JSON-RPC log, and the trust question of local commands.
//
// | Clause      | Tests |
// | AC-21.a–m   | ac21_* |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { tr, userSettings } from "../harness";
import {
  census,
  trustHandlers,
  trustRequired,
  trustState,
} from "../m5a/helpers";
import { isOn } from "../m7a/helpers";
import {
  P,
  arg,
  bootRpc,
  byTestId,
  callCount,
  callResult,
  callsOf,
  editsOf,
  emitAll,
  entry,
  fill,
  find,
  inputIn,
  labelled,
  lastCall,
  mcpEntry,
  one,
  openRequest,
  order,
  readyLocalTools,
  rpcRows,
  server,
  settle,
  startSession,
  text,
  tools,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const field = (name: string) => find(`mcp-field-${name}`);

/** `search_files` chosen on a ready `Local tools`. */
async function searchForm(): Promise<string> {
  const tab = await readyLocalTools();
  await fireEvent.click(mcpEntry("search_files"));
  await find("mcp-form");
  return tab;
}

function lastArguments(): Json {
  const call = lastCall("mcp_call").call;
  return call.arguments ? JSON.parse(call.arguments) : {};
}

describe("AC-21 transport", () => {
  it("ac21_a_transport_switch_edits_the_transport_and_swaps_command_for_url", async () => {
    await bootRpc();
    await openRequest(P.localTools, true);
    const transport = await find("mcp-transport");
    expect(isOn(labelled(transport, tr("en", "mcp-transport-stdio")))).toBe(
      true,
    );
    expect(one("mcp-command")).not.toBeNull();
    expect(one("mcp-url")).toBeNull();
    await fireEvent.click(labelled(transport, tr("en", "mcp-transport-http")));
    await waitFor(() =>
      expect(editsOf("Mcp").at(-1)?.transport?.type).toBe("http"),
    );
    await waitFor(() => expect(one("mcp-url")).not.toBeNull());
    expect(one("mcp-command")).toBeNull();
  });
});

describe("AC-21 connect", () => {
  it("ac21_b_connect_listens_first_then_ready_shows_connected_and_lists_three_kinds", async () => {
    await bootRpc();
    const tab = await startSession(P.localTools, "mcp-connect");
    expect(lastCall("session_open")).toMatchObject({ id: P.localTools });
    const listened = order.indexOf(`listen:session://${tab}`);
    expect(listened, order.join(", ")).toBeGreaterThanOrEqual(0);
    expect(listened).toBeLessThan(order.indexOf("session_open"));

    await emitAll(tab, [{ type: "ready", server: server() }]);
    const status = tr("en", "mcp-status-connected", {
      transport: tr("en", "mcp-transport-stdio"),
    });
    await waitFor(() => expect(text(one("mcp-status"))).toBe(status));
    await waitFor(() =>
      expect(
        callsOf("mcp_list")
          .map((c) => c.kind)
          .sort(),
      ).toEqual(["prompt", "resource", "tool"]),
    );
    for (const c of callsOf("mcp_list")) expect(arg(c, "tab_id")).toBe(tab);
    const caps = text(await find("mcp-capability"));
    for (const [key, n] of [
      ["mcp-cap-tools", 6],
      ["mcp-cap-resources", 3],
      ["mcp-cap-prompts", 2],
    ] as const)
      expect(caps).toMatch(new RegExp(`${tr("en", key)}\\s*${n}`));
  });

  it("ac21_j_restart_closes_then_opens_and_disconnect_closes", async () => {
    await bootRpc();
    await readyLocalTools();
    const before = order.length;
    await fireEvent.click(await find("mcp-restart"));
    await waitFor(() => expect(callCount("session_open")).toBe(2));
    const after = order.slice(before);
    expect(
      after.indexOf("session_close"),
      after.join(", "),
    ).toBeGreaterThanOrEqual(0);
    expect(after.indexOf("session_close")).toBeLessThan(
      after.indexOf("session_open"),
    );

    const tab = arg(lastCall("session_open"), "tab_id");
    await emitAll(tab, [{ type: "ready", server: server() }]);
    const closes = callCount("session_close");
    await fireEvent.click(
      labelled(await find("mcp-editor"), tr("en", "mcp-disconnect")),
    );
    await waitFor(() => expect(callCount("session_close")).toBe(closes + 1));
    await settle(60);
    expect(callCount("session_open")).toBe(2);
  });
});

describe("AC-21 tools and form", () => {
  it("ac21_c_filter_matches_name_or_description_ignoring_case_and_accents", async () => {
    await bootRpc();
    await readyLocalTools();
    expect(byTestId("mcp-entry")).toHaveLength(6);
    const filter = await find("mcp-filter");
    await fill(filter, "search");
    await waitFor(() => expect(byTestId("mcp-entry")).toHaveLength(1));
    expect(text(byTestId("mcp-entry")[0])).toContain("search_files");
    await fill(filter, "GLOB");
    await waitFor(() =>
      expect(byTestId("mcp-entry").map(text)).toEqual([
        expect.stringContaining("search_files"),
      ]),
    );
    await fill(filter, "dïrectory");
    await waitFor(() =>
      expect(byTestId("mcp-entry").map(text)).toEqual([
        expect.stringContaining("list_dir"),
      ]),
    );
  });

  it("ac21_d_schema_form_labels_types_required_and_default", async () => {
    await bootRpc();
    await searchForm();
    expect(mcpEntry("search_files").getAttribute("aria-current")).toBe("true");
    expect(text(await field("pattern"))).toContain("string · required");
    const contains = text(await field("contains"));
    expect(contains).toContain("string");
    expect(contains).not.toContain("required");
    const limit = await field("limit");
    expect(text(limit)).toContain("integer · default 20");
    const input = inputIn(limit);
    expect(input.placeholder).toBe("20");
    expect(input.type).toBe("number");
  });

  it("ac21_e_call_tool_sends_the_form_as_typed_arguments_and_shows_the_result", async () => {
    await bootRpc();
    const tab = await searchForm();
    await fill(await field("pattern"), "**/*.yaml");
    await fill(await field("contains"), "baseUrl");
    await fill(await field("limit"), "5");
    await fireEvent.click(await find("mcp-call"));
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(arg(lastCall("mcp_call"), "tab_id")).toBe(tab);
    expect(lastCall("mcp_call").call).toMatchObject({
      kind: "tool",
      name: "search_files",
    });
    expect(lastArguments()).toEqual({
      pattern: "**/*.yaml",
      contains: "baseUrl",
      limit: 5,
    });
    const result = await find("mcp-result");
    await waitFor(() =>
      expect(text(result)).toContain("environments/dev.env.yaml"),
    );
    expect(text(result)).toContain('"isError": false');
  });

  it("ac21_e_empty_fields_are_not_sent", async () => {
    await bootRpc();
    await searchForm();
    await fill(await field("pattern"), "**/*.yaml");
    await fireEvent.click(await find("mcp-call"));
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(lastArguments()).toEqual({ pattern: "**/*.yaml" });
  });

  it("ac21_f_empty_required_field_blocks_the_call_and_is_marked_invalid", async () => {
    await bootRpc();
    await searchForm();
    await fireEvent.click(await find("mcp-call"));
    await waitFor(() =>
      expect(
        inputIn(one("mcp-field-pattern")!).getAttribute("aria-invalid"),
      ).toBe("true"),
    );
    await settle(60);
    expect(callCount("mcp_call")).toBe(0);
  });

  it("ac21_g_enum_is_a_select_boolean_a_switch_object_a_json_field_and_bad_json_blocks_the_call", async () => {
    const configure = entry("configure", "Configure the server", {
      schema_json: JSON.stringify({
        type: "object",
        properties: {
          mode: { type: "string", enum: ["fast", "safe"] },
          dry: { type: "boolean" },
          opts: { type: "object" },
          ids: { type: "array" },
        },
      }),
    });
    await bootRpc({
      handlers: {
        mcp_list: (a: Json) =>
          a.kind === "tool" ? [...tools(), configure] : [],
      },
    });
    await readyLocalTools();
    await fireEvent.click(mcpEntry("configure"));
    const mode = await field("mode");
    expect(
      mode.matches("select") || mode.querySelector("select") !== null,
    ).toBe(true);
    expect(
      (await field("dry")).querySelector(
        '[role="switch"], input[type="checkbox"]',
      ),
    ).not.toBeNull();
    for (const name of ["opts", "ids"]) {
      const el = await field(name);
      expect(
        el.matches("textarea") ||
          el.querySelector("textarea, .cm-editor") !== null,
        name,
      ).toBe(true);
    }
    const opts = await field("opts");
    const area = opts.querySelector<HTMLElement>("textarea");
    if (area) await fill(area, "{");
    else {
      const { EditorView } = await import("@codemirror/view");
      const view = EditorView.findFromDOM(
        opts.querySelector<HTMLElement>(".cm-editor")!,
      )!;
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: "{" },
        userEvent: "input.type",
      });
    }
    await fireEvent.click(await find("mcp-call"));
    await settle(80);
    expect(callCount("mcp_call")).toBe(0);
  });

  it("ac21_h_destructive_tool_asks_first_cancel_skips_and_run_calls", async () => {
    await bootRpc();
    await readyLocalTools();
    await fireEvent.click(mcpEntry("write_file"));
    await fireEvent.click(await find("mcp-call"));
    let confirm = await find("mcp-confirm");
    const run = tr("en", "mcp-confirm-run");
    const cancel = Array.from(
      confirm.querySelectorAll<HTMLElement>("button"),
    ).find((b) => text(b) !== run && text(b) !== "");
    expect(cancel).toBeDefined();
    await fireEvent.click(cancel!);
    await settle(60);
    expect(callCount("mcp_call")).toBe(0);

    await fireEvent.click(await find("mcp-call"));
    confirm = await find("mcp-confirm");
    await fireEvent.click(labelled(confirm, run));
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(lastCall("mcp_call").call).toMatchObject({
      kind: "tool",
      name: "write_file",
    });
  });

  it("ac21_l_an_is_error_result_shows_the_server_text_verbatim", async () => {
    const failed =
      '{\n  "content": [\n    {\n      "type": "text",\n      "text": "pattern is empty"\n    }\n  ],\n  "isError": true\n}';
    await bootRpc({
      handlers: {
        mcp_call: () => callResult({ result_json: failed, is_error: true }),
      },
    });
    await searchForm();
    await fill(await field("pattern"), "x");
    await fireEvent.click(await find("mcp-call"));
    const result = await find("mcp-result");
    await waitFor(() => expect(text(result)).toContain("pattern is empty"));
    expect(text(result)).toContain('"isError": true');
  });
});

describe("AC-21 log", () => {
  it("ac21_i_jsonrpc_log_rows_show_direction_method_id_ms_and_count_rpc_lines", async () => {
    await bootRpc();
    const tab = await readyLocalTools();
    await emitAll(tab, rpcRows());
    const log = await find("message-log");
    expect(log.dataset.variant).toBe("jsonrpc");
    const rows = byTestId("message-log-row", log).map(text);
    const init = rows.find((r) => r.includes("initialize") && r.includes("↑"));
    expect(init, rows.join(" | ")).toBeDefined();
    expect(init!.split(/\s+/)).toEqual(
      expect.arrayContaining(["↑", "initialize", "1", "—"]),
    );
    const reply = rows.find(
      (r) => r.includes("↓") && r.split(/\s+/).includes("84"),
    );
    expect(reply, rows.join(" | ")).toBeDefined();
    expect(reply!.split(/\s+/)).toContain("1");
    await waitFor(() =>
      expect(text(one("mcp-log-count"))).toBe(
        tr("en", "mcp-log-count", { count: 5 }),
      ),
    );
  });
});

describe("AC-21 trust", () => {
  function commandsTrust() {
    const ask = trustRequired(
      "folder",
      census({ total: 0, collection: false, folders: 0, requests: 0 }),
      "rpc-api",
    );
    ask.detail.commands = "2";
    const s = trustState({ ask });
    const handlers = trustHandlers(s, "/ws");
    const trust = handlers.workspace_trust_get;
    return {
      s,
      handlers: {
        ...handlers,
        workspace_trust_get: () => ({
          ...(trust({}) as Json),
          census: {
            ...census({ total: 0, collection: false, folders: 0, requests: 0 }),
            commands: 2,
          },
          origin: "folder",
        }),
        session_open: () => {
          if (s.state === "unknown") throw s.ask;
          return null;
        },
      },
    };
  }

  it("ac21_k_trust_required_asks_then_trust_reopens", async () => {
    const { s, handlers } = commandsTrust();
    await bootRpc({ settings: userSettings({ ...s.settings }), handlers });
    await openRequest(P.localTools, true);
    await fireEvent.click(await find("mcp-connect"));
    const alert = await find("trust-alert");
    await fireEvent.click(await find("trust-alert-trust", alert));
    await waitFor(() => expect(callCount("workspace_trust_set")).toBe(1));
    expect(lastCall("workspace_trust_set").decision).toBe("trust");
    await waitFor(() => expect(callCount("session_open")).toBe(2));
    expect(order.lastIndexOf("workspace_trust_set")).toBeLessThan(
      order.lastIndexOf("session_open"),
    );
  });

  it("ac21_k_cancelling_the_trust_question_does_not_open", async () => {
    const { s, handlers } = commandsTrust();
    await bootRpc({ settings: userSettings({ ...s.settings }), handlers });
    await openRequest(P.localTools, true);
    await fireEvent.click(await find("mcp-connect"));
    const alert = await find("trust-alert");
    await fireEvent.click(await find("trust-alert-deny", alert));
    await settle(100);
    expect(callCount("session_open")).toBe(1);
  });

  it("ac21_m_trust_alert_counts_local_commands_not_zero_scripts", async () => {
    const { s, handlers } = commandsTrust();
    await bootRpc({ settings: userSettings({ ...s.settings }), handlers });
    await openRequest(P.localTools, true);
    await fireEvent.click(await find("mcp-connect"));
    const alert = await find("trust-alert");
    const all = text(alert);
    expect(all).toContain(tr("en", "trust-part-commands", { count: 2 }));
    expect(all).toContain(tr("en", "trust-hint-commands"));
    expect(all).not.toContain("0 scripts");
  });
});
