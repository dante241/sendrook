// The form `SchemaForm` builds from a tool's `schema_json`, as shown by the MCP editor (`mcp-form`,
// one `mcp-field-<name>` per property): string / number / integer / boolean / enum fields, any other
// type as a JSON field, required marks, defaults as placeholders, and what Call Tool sends.
//
// Clause → test:
//   AC-21.d fields, labels, default placeholder    ac21_d_*
//   AC-21.e empty fields are not sent              ac21_e_*
//   AC-21.f required field left empty              ac21_f_*
//   AC-21.g enum, boolean, object / array, number  ac21_g_*
//
// Names come from "Hợp đồng chung — UI" (testids `mcp-editor`, `mcp-connect`, `mcp-entry` with
// `aria-current`, `mcp-form`, `mcp-field-<name>`, `mcp-call`; keys `mcp-field-type`,
// `mcp-field-required`, `mcp-field-default` as quoted in "Khoá Fluent của editor MCP"), "IPC" (`mcp_list`, `mcp_call(tab_id, call)`) and
// "Model" (`McpEntry.schema_json`, `McpCall.arguments` = JSON text, `SessionEvent::Ready`).

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { EditorView } from "@codemirror/view";
import { get } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  arg,
  bootWorkspace,
  callCount,
  calls,
  emitEvent,
  openRequest,
  request,
  tr,
  type Json,
} from "../../../../tests/acceptance/harness";
import { executeCommand } from "../../commands";
import { setLang } from "../../i18n";
import { tabs } from "../../stores/tabs";

const id = (s: string) => `01HXSCHEMAF${s}`.padEnd(26, "0");
const COLLECTION = id("C1");
const FS = id("R1");

const entry = (name: string, schema: Json): Json => ({
  name,
  title: null,
  description: null,
  schema_json: JSON.stringify(schema),
  uri: null,
  mime_type: null,
  destructive: false,
  read_only: false,
});

/** `search_files` of AC-21.d. */
const SEARCH = entry("search_files", {
  type: "object",
  properties: {
    pattern: { type: "string" },
    contains: { type: "string" },
    limit: { type: "integer", default: 20 },
  },
  required: ["pattern"],
});

/** AC-21.g: an enum, a boolean, an object, an array and a number. */
const CONFIGURE = entry("configure", {
  type: "object",
  properties: {
    mode: { type: "string", enum: ["fast", "safe"] },
    verbose: { type: "boolean" },
    options: { type: "object" },
    tags: { type: "array", items: { type: "string" } },
    ratio: { type: "number" },
  },
});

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

const REQ = request(FS, "Filesystem", "POST", "", {
  kind: "mcp",
  mcp: {
    transport: {
      type: "stdio",
      command: "npx -y @modelcontextprotocol/server-filesystem ./",
    },
  },
});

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
      children: [
        {
          id: FS,
          kind: "Request",
          name: REQ.name,
          method: REQ.method,
          url: REQ.url,
          request_kind: "mcp",
          children: [],
        },
      ],
    },
  ],
};

async function boot() {
  await bootWorkspace({
    requests: { [FS]: REQ },
    handlers: {
      workspace_open: () => ({ tree: TREE, warnings: [] }),
      workspace_tree: () => TREE,
      request_get: () => ({ request: REQ, dirty: false, conflict: null }),
      request_edit: () => ({ request: REQ, dirty: false, conflict: null }),
      session_open: () => null,
      session_close: () => null,
      session_clear: () => null,
      mcp_list: (a: Json) => (a.kind === "tool" ? [SEARCH, CONFIGURE] : []),
      mcp_call: () => ({
        result_json: "{}",
        is_error: false,
        input_required: false,
        elapsed_ms: 3,
      }),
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

function find(
  testid: string,
  root: ParentNode = document,
): Promise<HTMLElement> {
  return waitFor(
    () => one(testid, root) ?? Promise.reject(new Error(`no ${testid}`)),
  );
}

const entryRow = (name: string) =>
  all("mcp-entry").find((r) =>
    new RegExp(`(^|\\W)${name}(?![A-Za-z_])`).test(textOf(r)),
  );

/** Opens the request, connects, and selects tool `name`; returns the form. */
async function formOf(name: string): Promise<HTMLElement> {
  await openRequest(FS, true);
  const el = await find("mcp-editor");
  const tab = get(tabs).active!;
  await fireEvent.click(await find("mcp-connect", el));
  await waitFor(() => expect(callCount("session_open")).toBe(1));
  await emitEvent(`session://${tab}`, { type: "ready", server: SERVER });
  await waitFor(() => expect(entryRow(name)).toBeDefined());
  await fireEvent.click(entryRow(name)!);
  await waitFor(() =>
    expect(entryRow(name)!.getAttribute("aria-current")).toBe("true"),
  );
  return find("mcp-form", el);
}

const field = (name: string) => {
  const el = one(`mcp-field-${name}`);
  if (!el) throw new Error(`no field ${name}`);
  return el;
};

/** The control of field `name`: the test id's element or the control inside it. */
function control(
  name: string,
  selector = "input, select, textarea",
): HTMLElement {
  const el = field(name);
  return el.matches(selector)
    ? el
    : (el.querySelector<HTMLElement>(selector) ?? el);
}

/** The row of field `name`: the nearest element around its control that reads the name. */
function row(name: string): HTMLElement {
  let el: HTMLElement | null = field(name);
  while (el && !textOf(el).includes(name)) el = el.parentElement;
  if (!el) throw new Error(`no label for ${name}`);
  return el;
}

/** Types `value` into field `name`: a plain field or a code editor. */
async function fill(name: string, value: string) {
  const plain = control(name, "input, textarea");
  if (
    plain instanceof HTMLInputElement ||
    plain instanceof HTMLTextAreaElement
  ) {
    plain.focus();
    await fireEvent.input(plain, { target: { value } });
    await fireEvent.change(plain, { target: { value } });
    return;
  }
  const view = Array.from(
    field(name).querySelectorAll<HTMLElement>("[contenteditable]"),
  )
    .map((e) => EditorView.findFromDOM(e))
    .find((v): v is EditorView => v !== null);
  if (!view) throw new Error(`field ${name} has no text control`);
  view.focus();
  view.dispatch({
    changes: { from: 0, to: view.state.doc.length, insert: value },
  });
  await settle(0);
}

const callArgs = () =>
  JSON.parse((calls("mcp_call") as Json[]).at(-1)!.call.arguments || "{}");

async function call() {
  await fireEvent.click(await find("mcp-call"));
}

beforeEach(() => {
  setLang("en");
});

afterEach(() => {
  vi.restoreAllMocks();
  cleanup();
  setLang("en");
});

describe("fields", () => {
  it("ac21_d_search_files_has_pattern_required_contains_and_limit_with_its_default", async () => {
    await boot();
    const form = await formOf("search_files");
    for (const name of ["pattern", "contains", "limit"])
      expect(one(`mcp-field-${name}`, form), name).not.toBeNull();

    // Labels `string · required`, `string`, `integer · default 20`.
    expect(textOf(row("pattern"))).toMatch(/string\s*·\s*required/);
    expect(textOf(row("contains"))).toContain("string");
    expect(textOf(row("contains"))).not.toContain("required");
    expect(textOf(row("limit"))).toMatch(/integer\s*·\s*default 20/);
    expect(tr("en", "mcp-field-required")).toBe("required");
    expect(tr("en", "mcp-field-default", { value: "20" })).toBe("default 20");

    // `limit`: a number field with the default as placeholder.
    const limit = control("limit") as HTMLInputElement;
    expect(limit.getAttribute("placeholder")).toBe("20");
    expect(
      limit.type === "number" ||
        ["numeric", "decimal"].includes(limit.getAttribute("inputmode") ?? ""),
    ).toBe(true);
  });
});

describe("call", () => {
  it("ac21_e_empty_fields_are_not_sent", async () => {
    await boot();
    await formOf("search_files");
    await fill("pattern", "**/*.yaml");
    await call();
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(arg(calls("mcp_call")[0], "tab_id")).toBeTruthy();
    expect(callArgs()).toEqual({ pattern: "**/*.yaml" });
  });

  it("ac21_f_an_empty_required_field_is_marked_and_nothing_is_called", async () => {
    await boot();
    await formOf("search_files");
    await fill("contains", "baseUrl");
    await call();
    const invalid = () =>
      field("pattern").getAttribute("aria-invalid") === "true" ||
      control("pattern").getAttribute("aria-invalid") === "true";
    await waitFor(() => expect(invalid()).toBe(true));
    await settle();
    expect(callCount("mcp_call")).toBe(0);

    await fill("pattern", "*.md");
    await call();
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(callArgs()).toEqual({ pattern: "*.md", contains: "baseUrl" });
  });
});

describe("types", () => {
  it("ac21_g_enum_is_a_select_boolean_a_switch_object_and_array_json_fields", async () => {
    await boot();
    await formOf("configure");

    const mode = control("mode", "select");
    expect(mode).toBeInstanceOf(HTMLSelectElement);
    expect(
      Array.from((mode as HTMLSelectElement).options).map((o) => o.value),
    ).toEqual(expect.arrayContaining(["fast", "safe"]));

    const verbose = control("verbose", '[role="switch"]');
    expect(verbose.getAttribute("role")).toBe("switch");

    for (const name of ["options", "tags"]) {
      const f = field(name);
      expect(
        f.querySelector("select") ?? (f.matches("select") ? f : null),
        name,
      ).toBeNull();
      expect(
        f.querySelector('[role="switch"]') ??
          (f.matches('[role="switch"]') ? f : null),
        name,
      ).toBeNull();
    }

    (mode as HTMLSelectElement).value = "safe";
    await fireEvent.change(mode);
    await fireEvent.click(verbose);
    await fill("options", '{"depth": 2}');
    await fill("tags", '["a", "b"]');
    await fill("ratio", "0.5");
    await call();
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(callArgs()).toEqual({
      mode: "safe",
      verbose: true,
      options: { depth: 2 },
      tags: ["a", "b"],
      ratio: 0.5,
    });
  });

  it("ac21_g_invalid_json_in_a_json_field_calls_nothing", async () => {
    await boot();
    await formOf("configure");
    // `options` (object) is a JSON text field: a textarea, a text input or a code editor.
    const f = field("options");
    const text =
      f.matches("textarea, [contenteditable]") ||
      (f instanceof HTMLInputElement && f.type === "text") ||
      f.querySelector('textarea, input[type="text"], [contenteditable]') !==
        null;
    expect(text).toBe(true);

    await fill("options", '{"depth": ');
    await call();
    await settle(200);
    expect(callCount("mcp_call")).toBe(0);

    // Control: the same field with valid JSON is sent as a parsed object.
    await fill("options", '{"depth": 3, "deep": {"a": [1]}}');
    await call();
    await waitFor(() => expect(callCount("mcp_call")).toBe(1));
    expect(callArgs()).toEqual({ options: { depth: 3, deep: { a: [1] } } });
  });
});
