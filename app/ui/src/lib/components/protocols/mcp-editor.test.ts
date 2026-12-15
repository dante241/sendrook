// AC-24 "danh sách tool gập dưới 1285 px" is measured by the responsive gate (`responsive.js --check`, T20 in the
// AC-24 verify column), not here: jsdom has no layout. This file covers AC-24.b only.
//
// The request pane of an MCP request, driven through the whole app with a mocked IPC: the transport
// segmented control with its command or URL field, Connect / Restart / Disconnect, the status pill,
// the Tools / Resources / Prompts lists with their counts and filter, Call Tool with the confirm of a
// destructive tool, the Result block, the JSON-RPC log and the trust Alert of a local command.
//
// Clause → test:
//   AC-21.a transport stdio / Streamable HTTP      ac21_a_*
//   AC-21.b Connect, ready, lists after it, counts ac21_b_*
//   AC-21.c filter by name or description          ac21_c_*
//   AC-21.d / .f / .g form fields and types        schema-form.test.ts
//   AC-21.e Call Tool, arguments, Result           ac21_e_*
//   AC-21.h destructive tool confirm               ac21_h_*
//   AC-21.i JSON-RPC log and count                 ac21_i_*
//   AC-21.j Restart, Disconnect                    ac21_j_*
//   AC-21.k trust before a local command           ac21_k_*
//   AC-21.l error result                           ac21_l_*
//   AC-21.m trust Alert counts local commands      ac21_m_*
//   AC-22.c Vietnamese                             ac22_c_*
//   AC-24.b long command title                     ac24_b_*
//
// Names come from "Hợp đồng chung — UI" (testids `mcp-*`, `mcp-entry` with `aria-current`,
// `mcp-field-<name>`, `message-log` with `data-variant`; `trust.ftl` keys; `mcp.ftl` keys as quoted in "Khoá Fluent của editor MCP"), "IPC"
// (`session_open`, `session_close`, `mcp_list(tab_id, kind)`, `mcp_call(tab_id, call)`) and "Model"
// (`McpSpec`, `McpTransport` tag `type`, `McpEntry`, `McpCallResult`, `SessionEvent::Ready`,
// `SessionMessage.rpc`). `trust-alert*` test ids are those of the existing `TrustAlert`.

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { get } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  arg,
  bootWorkspace,
  callCount,
  calls,
  emitEvent,
  errorInfo,
  ipcLog,
  lastCall,
  listenerTargets,
  openRequest,
  press,
  request,
  tr,
  type Json,
} from "../../../../tests/acceptance/harness";
import { choose, faceLabel } from "../../../test/picker";
import { executeCommand } from "../../commands";
import { setLang } from "../../i18n";
import { tabs } from "../../stores/tabs";

const id = (s: string) => `01HXMCPEDIT${s}`.padEnd(26, "0");
const COLLECTION = id("C1");
const FS = id("R1");
const LONG = id("R2");

const COMMAND = "npx -y @modelcontextprotocol/server-filesystem ./";
// AC-24.b: a command of 200 characters.
const LONG_COMMAND = `node ./servers/${"x".repeat(200 - "node ./servers/".length)}`;

const entry = (name: string, patch: Json = {}): Json => ({
  name,
  title: null,
  description: null,
  schema_json: null,
  uri: null,
  mime_type: null,
  destructive: false,
  read_only: false,
  ...patch,
});

/** `search_files` of AC-21.d: `pattern` required, `contains`, `limit` default 20. */
const SEARCH_SCHEMA = JSON.stringify({
  type: "object",
  properties: {
    pattern: { type: "string" },
    contains: { type: "string" },
    limit: { type: "integer", default: 20 },
  },
  required: ["pattern"],
});

const WRITE_SCHEMA = JSON.stringify({
  type: "object",
  properties: { path: { type: "string" }, content: { type: "string" } },
  required: ["path", "content"],
});

const pathSchema = JSON.stringify({
  type: "object",
  properties: { path: { type: "string" } },
  required: ["path"],
});

/** AC-21.b: 6 tools, 3 resources, 2 prompts. */
const TOOLS = [
  entry("search_files", {
    description: "Tìm tệp theo mẫu glob",
    schema_json: SEARCH_SCHEMA,
    read_only: true,
  }),
  entry("read_file", { description: "Read a file", schema_json: pathSchema }),
  entry("write_file", {
    description: "Write a file",
    schema_json: WRITE_SCHEMA,
    destructive: true,
  }),
  entry("list_directory", {
    description: "List a directory",
    schema_json: pathSchema,
  }),
  entry("move_file", { description: "Move a file", schema_json: pathSchema }),
  entry("get_file_info", {
    description: "File metadata",
    schema_json: pathSchema,
  }),
];
const RESOURCES = [
  entry("README", { uri: "file:///README.md", mime_type: "text/markdown" }),
  entry("config", { uri: "file:///config/app.yaml" }),
  entry("notes", { uri: "file:///notes.txt" }),
];
const PROMPTS = [entry("review_code"), entry("summarize")];
const LISTS: Record<string, Json[]> = {
  tool: TOOLS,
  resource: RESOURCES,
  prompt: PROMPTS,
};

const RESULT_JSON = JSON.stringify(
  {
    content: [{ type: "text", text: "config/app.yaml: baseUrl: https://api" }],
  },
  null,
  2,
);

const SERVER = {
  era: "modern",
  protocol_version: "2026-07-28",
  name: "filesystem",
  version: "1.0.0",
  tools: true,
  resources: true,
  prompts: true,
  instructions: null,
};

function requests(): Record<string, Json> {
  const mcp = (rid: string, name: string, command: string) =>
    request(rid, name, "POST", "", {
      kind: "mcp",
      mcp: { transport: { type: "stdio", command } },
    });
  return {
    [FS]: mcp(FS, "Filesystem", COMMAND),
    [LONG]: mcp(LONG, "Long command", LONG_COMMAND),
  };
}

function leaf(r: Json): Json {
  return {
    id: r.id,
    kind: "Request",
    name: r.name,
    method: r.method,
    url: r.url,
    request_kind: r.kind ?? "http",
    children: [],
  };
}

const TREE = {
  root: "/w",
  name: "mcp-api",
  read_only: false,
  nodes: [
    {
      id: COLLECTION,
      kind: "Collection",
      name: "Servers",
      method: null,
      url: null,
      request_kind: null,
      children: [FS, LONG].map((k) => leaf(requests()[k])),
    },
  ],
};

/** Listener counts on `session://<tab>` seen by each `session_open`. */
let heardAtOpen: number[] = [];

/** Serves the requests and applies `RequestEdit::Mcp` / `Url` to the drafts, like the engine. */
async function boot(handlers: Record<string, (a: Json) => unknown> = {}) {
  heardAtOpen = [];
  const reqs = requests();
  const drafts: Record<string, Json> = {};
  const draft = (rid: string) => ({
    request: drafts[rid] ?? reqs[rid],
    dirty: Boolean(drafts[rid]),
    conflict: null,
  });
  await bootWorkspace({
    requests: reqs,
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      request_get: (a: Json) => draft(a.id),
      request_edit: (a: Json) => {
        const prev = drafts[a.id] ?? reqs[a.id];
        const [kind, value] = Object.entries(a.edit)[0] as [string, Json];
        if (kind === "Mcp") drafts[a.id] = { ...prev, mcp: value };
        else if (kind === "Url") drafts[a.id] = { ...prev, url: value };
        else drafts[a.id] = prev;
        return draft(a.id);
      },
      session_open: (a: Json) => {
        heardAtOpen.push(
          listenerTargets(`session://${arg(a, "tab_id")}`).length,
        );
        return null;
      },
      session_close: () => null,
      session_clear: () => null,
      workspace_trust_set: () => null,
      mcp_list: (a: Json) => LISTS[a.kind],
      mcp_call: () => ({
        result_json: RESULT_JSON,
        is_error: false,
        input_required: false,
        elapsed_ms: 84,
      }),
      ...handlers,
    },
  });
  await executeCommand("expand-all");
  await waitFor(() =>
    expect(
      document.querySelector(`[data-testid="tree-row"][data-id="${FS}"]`),
    ).not.toBeNull(),
  );
}

const one = (testid: string, root: ParentNode = document) =>
  root.querySelector<HTMLElement>(`[data-testid="${testid}"]`);
const all = (testid: string, root: ParentNode = document) =>
  Array.from(root.querySelectorAll<HTMLElement>(`[data-testid="${testid}"]`));
const textOf = (el: Element | null | undefined) =>
  (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const settle = (ms = 100) => new Promise((r) => setTimeout(r, ms));
const activeTab = () => get(tabs).active!;

function find(
  testid: string,
  root: ParentNode = document,
): Promise<HTMLElement> {
  return waitFor(
    () => one(testid, root) ?? Promise.reject(new Error(`no ${testid}`)),
  );
}

/** Opens `rid` pinned and returns its MCP editor once shown. */
async function editorOf(rid: string): Promise<HTMLElement> {
  await openRequest(rid, true);
  return find("mcp-editor");
}

/** The deepest element under `root` reading `label` (as text, `aria-label` or `title`). */
function labelled(root: ParentNode, label: string): HTMLElement | undefined {
  return Array.from(root.querySelectorAll<HTMLElement>("*"))
    .filter(
      (e) =>
        textOf(e) === label ||
        e.getAttribute("aria-label") === label ||
        e.getAttribute("title") === label,
    )
    .at(-1);
}

/** The option of segmented control `testid` reading Fluent `key` in `lang`. */
function option(
  testid: string,
  key: string,
  lang = "en",
): Promise<HTMLElement> {
  const label = tr(lang, key);
  return waitFor(
    () =>
      labelled(one(testid) ?? document.createElement("div"), label) ??
      Promise.reject(new Error(`${testid} has no option ${label}`)),
  );
}

/** The option of `mcp-capability` reading `label` followed by its count. */
function capability(label: string): HTMLElement | undefined {
  const re = new RegExp(`^${label}\\s*\\d+$`);
  return Array.from(
    (one("mcp-capability") ?? document).querySelectorAll<HTMLElement>("*"),
  )
    .filter((e) => re.test(textOf(e)))
    .at(-1);
}

function mcpEdits(rid: string): Json[] {
  return (calls("request_edit") as Json[]).filter(
    (a) => arg(a, "id") === rid && a.edit && "Mcp" in a.edit,
  );
}
const lastMcpEdit = (rid: string) => mcpEdits(rid).at(-1)?.edit.Mcp;

const entryRow = (name: string, root: ParentNode = document) =>
  all("mcp-entry", root).find((r) =>
    new RegExp(`(^|\\W)${name}(?![A-Za-z_])`).test(textOf(r)),
  );

/** The control of form field `name`: the test id's element or the field inside it. */
function control(name: string): HTMLInputElement | HTMLTextAreaElement {
  const el = one(`mcp-field-${name}`);
  if (!el) throw new Error(`no field ${name}`);
  if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)
    return el;
  const inner = el.querySelector<HTMLInputElement | HTMLTextAreaElement>(
    "input, textarea",
  );
  if (!inner) throw new Error(`field ${name} has no text control`);
  return inner;
}

async function fill(name: string, value: string) {
  const c = control(name);
  c.focus();
  await fireEvent.input(c, { target: { value } });
  await fireEvent.change(c, { target: { value } });
}

const emit = (tab: string, event: Json) => emitEvent(`session://${tab}`, event);

/** Connects the shown request and delivers `ready`; returns the tab. */
async function connected(el: HTMLElement): Promise<string> {
  const tab = activeTab();
  await fireEvent.click(await find("mcp-connect", el));
  await waitFor(() => expect(callCount("session_open")).toBeGreaterThan(0));
  await emit(tab, { type: "ready", server: SERVER });
  await waitFor(() => expect(entryRow("search_files", el)).toBeDefined());
  return tab;
}

/** Selects tool `name` and waits for its form. */
async function pick(el: HTMLElement, name: string) {
  await fireEvent.click(entryRow(name, el)!);
  await waitFor(() =>
    expect(entryRow(name, el)!.getAttribute("aria-current")).toBe("true"),
  );
  await find("mcp-form", el);
}

const callArgs = (n = -1) =>
  JSON.parse((calls("mcp_call") as Json[]).at(n)!.call.arguments ?? "{}");

beforeEach(() => {
  setLang("en");
});

afterEach(() => {
  vi.restoreAllMocks();
  cleanup();
  setLang("en");
});

describe("request kind", () => {
  it("the kind pop-up leads the bar on MCP and switches the request back to HTTP", async () => {
    await boot();
    const el = await editorOf(FS);
    const kind = await find("mcp-kind", el);
    expect(faceLabel(kind)).toBe(tr("en", "request-kind-mcp"));
    expect(el.querySelector("[data-testid]")).toBe(kind);
    await choose(kind, tr("en", "request-kind-http"));
    await waitFor(() =>
      expect(calls("request_edit")).toContainEqual(
        expect.objectContaining({ id: FS, edit: { Kind: "http" } }),
      ),
    );
  });
});

describe("transport", () => {
  it("ac21_a_the_transport_switches_between_stdio_command_and_http_url", async () => {
    await boot();
    const el = await editorOf(FS);
    const command = await find("mcp-command", el);
    expect(
      command instanceof HTMLInputElement
        ? command.value
        : (command.querySelector("input")?.value ?? textOf(command)),
    ).toContain(COMMAND);
    expect(one("mcp-url", el)).toBeNull();

    await fireEvent.click(await option("mcp-transport", "mcp-transport-http"));
    await waitFor(() => expect(lastMcpEdit(FS)?.transport?.type).toBe("http"));
    await find("mcp-url", el);
    expect(one("mcp-command", el)).toBeNull();

    await fireEvent.click(await option("mcp-transport", "mcp-transport-stdio"));
    await waitFor(() => expect(lastMcpEdit(FS)?.transport?.type).toBe("stdio"));
    await find("mcp-command", el);
    expect(one("mcp-url", el)).toBeNull();
  });

  it("ac24_b_a_command_of_200_characters_has_the_full_command_as_title", async () => {
    await boot();
    const el = await editorOf(LONG);
    expect(LONG_COMMAND).toHaveLength(200);
    expect((await find("mcp-command", el)).getAttribute("title")).toBe(
      LONG_COMMAND,
    );
  });
});

describe("connect", () => {
  it("ac21_b_connect_opens_the_session_and_ready_lists_tools_resources_and_prompts", async () => {
    await boot();
    const el = await editorOf(FS);
    const tab = activeTab();
    const connect = await find("mcp-connect", el);
    expect(textOf(connect)).toContain(tr("en", "mcp-connect"));
    expect(tr("en", "mcp-status-connected", { transport: "stdio" })).toBe(
      "stdio · connected",
    );
    // The pill is not `connected` before Connect, nor before the server is ready.
    expect(textOf(one("mcp-status", el))).not.toContain("stdio · connected");
    await fireEvent.click(connect);
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    expect(arg(lastCall("session_open"), "tab_id")).toBe(tab);
    expect(arg(lastCall("session_open"), "id")).toBe(FS);
    expect(heardAtOpen[0]).toBeGreaterThan(0);
    await settle();
    expect(textOf(one("mcp-status", el))).not.toContain("stdio · connected");
    expect(callCount("mcp_list")).toBe(0);
    // The lists are asked once the server is ready.
    await emit(tab, { type: "ready", server: SERVER });
    await waitFor(() =>
      expect(textOf(one("mcp-status", el))).toContain("stdio · connected"),
    );
    await waitFor(() =>
      expect((calls("mcp_list") as Json[]).map((a) => a.kind).sort()).toEqual([
        "prompt",
        "resource",
        "tool",
      ]),
    );
    for (const a of calls("mcp_list") as Json[])
      expect(arg(a, "tab_id")).toBe(tab);

    await waitFor(() => {
      expect(capability(tr("en", "mcp-cap-tools"))).toBeDefined();
      expect(textOf(capability(tr("en", "mcp-cap-tools")))).toMatch(/(^|\D)6$/);
      expect(textOf(capability(tr("en", "mcp-cap-resources")))).toMatch(
        /(^|\D)3$/,
      );
      expect(textOf(capability(tr("en", "mcp-cap-prompts")))).toMatch(
        /(^|\D)2$/,
      );
    });
    expect(all("mcp-entry", el)).toHaveLength(6);
    // Server data is shown as is.
    for (const t of TOOLS) expect(entryRow(t.name, el)).toBeDefined();

    await fireEvent.click(capability(tr("en", "mcp-cap-resources"))!);
    await waitFor(() => expect(all("mcp-entry", el)).toHaveLength(3));
  });

  it("ac21_j_restart_closes_then_opens_and_disconnect_closes", async () => {
    await boot();
    const el = await editorOf(FS);
    const tab = await connected(el);

    const before = ipcLog.length;
    await fireEvent.click(await find("mcp-restart", el));
    await waitFor(() => expect(callCount("session_open")).toBe(2));
    const after = ipcLog.slice(before);
    const closeAt = after.indexOf("session_close");
    expect(closeAt).toBeGreaterThanOrEqual(0);
    expect(after.indexOf("session_open", closeAt)).toBeGreaterThan(closeAt);
    expect(arg(lastCall("session_close"), "tab_id")).toBe(tab);
    expect(arg(lastCall("session_open"), "tab_id")).toBe(tab);

    await emit(tab, { type: "ready", server: SERVER });
    const closes = callCount("session_close");
    const disconnect = await waitFor(
      () =>
        labelled(el, tr("en", "mcp-disconnect")) ??
        Promise.reject(new Error("no Disconnect")),
    );
    await fireEvent.click(disconnect);
    await waitFor(() => expect(callCount("session_close")).toBe(closes + 1));
    expect(arg(lastCall("session_close"), "tab_id")).toBe(tab);
    expect(callCount("session_open")).toBe(2);
  });
});

describe("list", () => {
  it("ac21_c_the_filter_keeps_rows_matching_name_or_description_ignoring_case_and_marks", async () => {
    await boot();
    const el = await editorOf(FS);
    await connected(el);
    const filter = await find("mcp-filter", el);
    const input =
      filter instanceof HTMLInputElement
        ? filter
        : filter.querySelector<HTMLInputElement>("input")!;
    const filterBy = async (q: string) => {
      input.focus();
      await fireEvent.input(input, { target: { value: q } });
    };

    await filterBy("search");
    await waitFor(() => expect(all("mcp-entry", el)).toHaveLength(1));
    expect(entryRow("search_files", el)).toBeDefined();

    // Description `Tìm tệp theo mẫu glob`, typed without marks and in capitals.
    await filterBy("TIM TEP");
    await waitFor(() => expect(all("mcp-entry", el)).toHaveLength(1));
    expect(entryRow("search_files", el)).toBeDefined();

    await filterBy("");
    await waitFor(() => expect(all("mcp-entry", el)).toHaveLength(6));
  });
});

describe("call", () => {
  it("ac21_e_call_tool_sends_the_form_as_arguments_and_shows_the_result", async () => {
    await boot();
    const el = await editorOf(FS);
    const tab = await connected(el);
    await pick(el, "search_files");
    await fill("pattern", "**/*.yaml");
    await fill("contains", "baseUrl");
    await fill("limit", "5");
    const call = await find("mcp-call", el);
    expect(textOf(call)).toContain(tr("en", "mcp-call-tool"));
    await fireEvent.click(call);
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    const sent = lastCall("mcp_call");
    expect(arg(sent, "tab_id")).toBe(tab);
    expect(sent.call.kind).toBe("tool");
    expect(sent.call.name).toBe("search_files");
    // `limit` is a number, not a string (AC-21 example).
    expect(callArgs()).toEqual({
      pattern: "**/*.yaml",
      contains: "baseUrl",
      limit: 5,
    });
    // Result: the pretty JSON (whitespace-insensitive).
    await waitFor(() =>
      expect(textOf(one("mcp-result", el))).toContain(
        RESULT_JSON.replace(/\s+/g, " "),
      ),
    );
  });

  it("ac21_h_a_destructive_tool_asks_first_cancel_calls_nothing_run_calls", async () => {
    await boot();
    const el = await editorOf(FS);
    await connected(el);
    await pick(el, "write_file");
    await fill("path", "notes.txt");
    await fill("content", "hello");

    await fireEvent.click(await find("mcp-call", el));
    let confirm = await find("mcp-confirm");
    expect(textOf(confirm)).toContain(
      tr("en", "mcp-confirm-title", { tool: "write_file" }),
    );
    const run = () =>
      labelled(one("mcp-confirm")!, tr("en", "mcp-confirm-run"));
    expect(run()).toBeDefined();
    // Cancel: the confirm's other answer.
    const cancel = Array.from(
      confirm.querySelectorAll<HTMLElement>("button"),
    ).find((b) => !b.contains(run()!) && b !== run());
    expect(cancel).toBeDefined();
    await fireEvent.click(cancel!);
    await waitFor(() => expect(one("mcp-confirm")).toBeNull());
    await settle();
    expect(callCount("mcp_call")).toBe(0);

    await fireEvent.click(await find("mcp-call", el));
    confirm = await find("mcp-confirm");
    await fireEvent.click(run()!);
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(lastCall("mcp_call").call.name).toBe("write_file");
    expect(callArgs()).toEqual({ path: "notes.txt", content: "hello" });
  });

  it("ac21_l_an_error_result_shows_the_server_content_verbatim_in_an_error_state", async () => {
    const failing = JSON.stringify(
      { content: [{ type: "text", text: "EACCES: permission denied, /etc" }] },
      null,
      2,
    );
    let isError = false;
    await boot({
      mcp_call: () => ({
        result_json: failing,
        is_error: isError,
        input_required: false,
        elapsed_ms: 12,
      }),
    });
    const el = await editorOf(FS);
    await connected(el);
    await pick(el, "search_files");
    await fill("pattern", "/etc/*");

    // Markup of the Result block without its text: what tells an error result from a good one.
    const look = () => {
      const copy = one("mcp-result", el)!.cloneNode(true) as HTMLElement;
      const walker = document.createTreeWalker(copy, NodeFilter.SHOW_TEXT);
      const texts: Node[] = [];
      while (walker.nextNode()) texts.push(walker.currentNode);
      for (const t of texts) t.textContent = "";
      return copy.outerHTML;
    };

    await fireEvent.click(await find("mcp-call", el));
    await waitFor(() =>
      expect(textOf(one("mcp-result", el))).toContain("EACCES"),
    );
    const good = look();

    isError = true;
    await fireEvent.click(await find("mcp-call", el));
    await waitFor(() => expect(callCount("mcp_call")).toBe(2));
    await waitFor(() => expect(look()).not.toBe(good));
    expect(textOf(one("mcp-result", el))).toContain(
      failing.replace(/\s+/g, " "),
    );
  });
});

describe("log", () => {
  it("ac21_i_the_jsonrpc_log_shows_direction_method_id_and_ms_and_counts_rpc_lines", async () => {
    await boot();
    const el = await editorOf(FS);
    const tab = await connected(el);
    const T0 = new Date(2026, 11, 14, 9, 30).getTime() * 1000;
    const rpc = (
      seq: number,
      dir: "sent" | "received",
      preview: string,
      info: Json,
    ) =>
      emit(tab, {
        type: "message",
        seq,
        dir,
        at_unix_us: T0 + seq * 1000,
        kind: "rpc",
        preview,
        size: preview.length,
        sse_event: null,
        sse_id: null,
        rpc: {
          method: null,
          id: null,
          elapsed_ms: null,
          error_code: null,
          ...info,
        },
      });
    await rpc(
      1,
      "sent",
      '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}',
      { method: "initialize", id: "1" },
    );
    await rpc(
      2,
      "received",
      '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2026-07-28"}}',
      { id: "1", elapsed_ms: 84 },
    );
    await rpc(
      3,
      "sent",
      '{"jsonrpc":"2.0","method":"notifications/initialized"}',
      { method: "notifications/initialized" },
    );
    await rpc(4, "sent", '{"jsonrpc":"2.0","id":2,"method":"tools/list"}', {
      method: "tools/list",
      id: "2",
    });
    await rpc(5, "received", '{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}', {
      id: "2",
      elapsed_ms: 7,
    });
    // A stderr line is no JSON-RPC message.
    await emit(tab, {
      type: "message",
      seq: 6,
      dir: "received",
      at_unix_us: T0 + 6000,
      kind: "stderr",
      preview: "server started",
      size: 14,
      sse_event: null,
      sse_id: null,
    });

    const log = await find("mcp-log", el);
    const view = one("message-log", log) ?? one("message-log", el)!;
    expect(view.dataset.variant).toBe("jsonrpc");
    const row = (n: number) =>
      all("message-log-row", el).find((r) => Number(r.dataset.seq) === n);
    await waitFor(() => expect(row(5)).toBeDefined());
    // `↑ initialize 1 —`: direction, method, id, no ms.
    expect(textOf(row(1))).toMatch(/↑\s*initialize\s*1\s*—/);
    // `↓ result · … 1 84`: direction, summary, id, ms.
    expect(textOf(row(2))).toMatch(/↓\s*result\s*·/);
    expect(textOf(row(2))).toMatch(/(^|\D)1(\D|$)/);
    expect(textOf(row(2))).toMatch(/(^|\D)84(\D|$)/);
    await waitFor(() =>
      expect(textOf(one("mcp-log-count", el))).toBe(
        tr("en", "mcp-log-count", { count: 5 }),
      ),
    );
    expect(tr("en", "mcp-log-count", { count: 5 })).toBe("5 messages");
  });
});

describe("trust", () => {
  const refused = (commands: string) =>
    errorInfo("workspace.trust_required", {
      name: "mcp-api",
      total: "0",
      collection: "false",
      folders: "0",
      requests: "0",
      commands,
      origin: "folder",
    });

  it("ac21_k_trust_records_the_answer_and_opens_again", async () => {
    let refuse = true;
    await boot({
      session_open: (a: Json) => {
        heardAtOpen.push(
          listenerTargets(`session://${arg(a, "tab_id")}`).length,
        );
        if (refuse) {
          refuse = false;
          throw refused("1");
        }
        return null;
      },
    });
    const el = await editorOf(FS);
    await fireEvent.click(await find("mcp-connect", el));
    await fireEvent.click(await find("trust-alert-trust"));
    await waitFor(() => expect(callCount("session_open")).toBe(2));
    expect(callCount("workspace_trust_set")).toBe(1);
    expect(lastCall("workspace_trust_set").decision).toBe("trust");
    const log = ipcLog.filter(
      (c) => c === "workspace_trust_set" || c === "session_open",
    );
    expect(log).toEqual([
      "session_open",
      "workspace_trust_set",
      "session_open",
    ]);
  });

  it("ac21_k_cancelling_the_trust_alert_opens_nothing", async () => {
    await boot({
      session_open: () => {
        throw refused("1");
      },
    });
    const el = await editorOf(FS);
    await fireEvent.click(await find("mcp-connect", el));
    await fireEvent.click(await find("trust-alert-deny"));
    await waitFor(() => expect(one("trust-alert")).toBeNull());
    await settle();
    expect(callCount("session_open")).toBe(1);
  });

  it("ac21_k_mod_enter_connects_through_the_trust_alert_and_mod_period_disconnects", async () => {
    let refuse = true;
    await boot({
      session_open: () => {
        if (refuse) {
          refuse = false;
          throw refused("1");
        }
        return null;
      },
    });
    const el = await editorOf(FS);
    const tab = activeTab();
    await find("mcp-connect", el);
    press("Enter", { mod: true });
    await fireEvent.click(await find("trust-alert-trust"));
    await waitFor(() => expect(callCount("session_open")).toBe(2));
    await emit(tab, { type: "ready", server: SERVER });
    await waitFor(() =>
      expect(textOf(one("mcp-status", el))).toContain("stdio · connected"),
    );
    // A second Mod+Enter on the connected tab opens nothing more.
    press("Enter", { mod: true });
    await settle();
    expect(callCount("session_open")).toBe(2);
    press(".", { mod: true });
    await waitFor(() => expect(callCount("session_close")).toBe(1));
    expect(arg(lastCall("session_close"), "tab_id")).toBe(tab);
    await waitFor(() => expect(one("mcp-connect", el)).not.toBeNull());
  });

  it("ac21_m_the_trust_alert_counts_local_commands_and_hints_without_zero_scripts", async () => {
    await boot({
      session_open: () => {
        throw refused("2");
      },
    });
    const el = await editorOf(FS);
    await fireEvent.click(await find("mcp-connect", el));
    const alert = await find("trust-alert");
    expect(tr("en", "trust-part-commands", { count: 2 })).toBe(
      "2 local commands",
    );
    expect(textOf(alert)).toContain("2 local commands");
    expect(textOf(alert)).toContain(tr("en", "trust-hint-commands"));
    expect(textOf(alert)).not.toContain("0 scripts");
  });
});

describe("Vietnamese", () => {
  it("ac22_c_fluent_labels_of_the_mcp_editor_read_in_vietnamese_and_tool_names_stay", async () => {
    await boot();
    setLang("vi");
    const el = await editorOf(FS);
    const differs = (key: string) =>
      expect(tr("vi", key), key).not.toBe(tr("en", key));
    const reads = (e: Element | null | undefined, label: string) =>
      Boolean(e) &&
      (textOf(e).includes(label) ||
        e!.getAttribute("aria-label") === label ||
        e!.getAttribute("title") === label);

    for (const key of ["mcp-connect", "mcp-call-tool", "mcp-cap-tools"])
      differs(key);
    expect(reads(await find("mcp-connect", el), tr("vi", "mcp-connect"))).toBe(
      true,
    );
    for (const key of ["mcp-transport-stdio", "mcp-transport-http"])
      expect(await option("mcp-transport", key, "vi"), key).toBeDefined();

    await connected(el);
    for (const key of ["mcp-cap-tools", "mcp-cap-resources", "mcp-cap-prompts"])
      expect(capability(tr("vi", key)), key).toBeDefined();
    expect(reads(one("mcp-restart", el), tr("vi", "mcp-restart"))).toBe(true);
    // Tool names from the server are not translated.
    expect(entryRow("search_files", el)).toBeDefined();
    await pick(el, "search_files");
    expect(reads(one("mcp-call", el), tr("vi", "mcp-call-tool"))).toBe(true);
  });
});
