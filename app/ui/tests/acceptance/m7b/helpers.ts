// Helpers of the gRPC / MCP acceptance files: the "Fixture GUI" as a mocked IPC world on top of the
// harness (collection `RPC` → Greeter.SayHello, Greeter.Chat, Greeter.Fresh (gRPC), Local tools, Remote
// tools (MCP); collection `Demo` → Get JSON), the services, skeleton, tool / resource / prompt lists and
// call result the commands answer, `session://<tab>` events, and lookups by `data-testid`, role and
// Fluent text only. `request_edit` applies `Kind`, `Grpc` and `Mcp` edits to the mocked requests.

import { fireEvent, waitFor } from "@testing-library/svelte";
import { expect } from "vitest";
import {
  arg,
  bootWorkspace,
  byTestId,
  callCount,
  calls,
  emitEvent,
  envSnapshot,
  environment,
  kv,
  lastCall,
  one,
  openRequest,
  request,
  userSettings,
  variable,
  type Json,
  type World,
} from "../harness";
import { find, settle, text } from "../m7a/helpers";

export {
  arg,
  byTestId,
  callCount,
  calls,
  emitEvent,
  find,
  lastCall,
  one,
  openRequest,
  settle,
  text,
  type Json,
};

// ---------------------------------------------------------------- ids

export const P = {
  demo: "01HXACCEPTM7B00000000DEMO1",
  getJson: "01HXACCEPTM7B0000000GETJSN",
  rpc: "01HXACCEPTM7B0000000RPCCOL",
  sayHello: "01HXACCEPTM7B000000SAYHELO",
  chat: "01HXACCEPTM7B00000000GCHAT",
  fresh: "01HXACCEPTM7B0000000GFRESH",
  localTools: "01HXACCEPTM7B000000LOCALTL",
  remoteTools: "01HXACCEPTM7B00000REMOTETL",
  env: "01HXACCEPTM7B0000000LOCENV",
  created: "01HXACCEPTM7B0000000NEWREQ",
} as const;

// ---------------------------------------------------------------- fixture GUI

export const STREAM_METHOD = "helloworld.Greeter/SayHelloStream";
export const CHAT_METHOD = "helloworld.Greeter/Chat";
export const MESSAGE = '{ "name": "Sendrook", "times": 3 }';
export const COMMAND = "npx -y @acme/files-mcp --root ./fixtures";
export const SKELETON = '{\n  "name": "",\n  "times": 0\n}';

export function grpcRequest(
  id: string,
  name: string,
  method: string,
  message = "",
  headers: Json[] = [],
): Json {
  return request(id, name, "POST", "grpcs://{{grpcHost}}:443", {
    kind: "grpc",
    headers,
    grpc: { source: { type: "reflection" }, method, message },
  });
}

export function rpcRequests(): Record<string, Json> {
  return {
    [P.getJson]: request(P.getJson, "Get JSON", "GET", "https://api.test/ping"),
    [P.sayHello]: grpcRequest(
      P.sayHello,
      "Greeter.SayHello",
      STREAM_METHOD,
      MESSAGE,
      [kv("X-Trace", "t1"), kv("X-Tenant", "acme")],
    ),
    [P.chat]: grpcRequest(P.chat, "Greeter.Chat", CHAT_METHOD),
    [P.fresh]: grpcRequest(
      P.fresh,
      "Greeter.Fresh",
      "helloworld.Greeter/SayHello",
    ),
    [P.localTools]: request(P.localTools, "Local tools", "POST", "", {
      kind: "mcp",
      mcp: {
        transport: { type: "stdio", command: COMMAND },
        call: { kind: "tool", name: "search_files" },
      },
    }),
    [P.remoteTools]: request(
      P.remoteTools,
      "Remote tools",
      "POST",
      "{{mcpUrl}}/mcp",
      {
        kind: "mcp",
        mcp: {
          transport: { type: "http" },
          call: { kind: "tool", name: "search_files" },
        },
      },
    ),
  };
}

function node(r: Json): Json {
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

/** `Demo` → Get JSON; `RPC` → every other request, in insertion order. */
export function rpcTree(requests: Record<string, Json>): Json {
  const all = Object.values(requests);
  return {
    root: "/ws",
    name: "rpc-api",
    read_only: false,
    nodes: [
      {
        id: P.demo,
        kind: "Collection",
        name: "Demo",
        method: null,
        url: null,
        request_kind: null,
        children: all.filter((r) => r.id === P.getJson).map(node),
      },
      {
        id: P.rpc,
        kind: "Collection",
        name: "RPC",
        method: null,
        url: null,
        request_kind: null,
        children: all.filter((r) => r.id !== P.getJson).map(node),
      },
    ],
  };
}

const method = (name: string, kind: string): Json => ({
  name,
  path: `helloworld.Greeter/${name}`,
  kind,
  input: "helloworld.HelloRequest",
  output: "helloworld.HelloReply",
});

export function services(): Json {
  return {
    fetched_unix_ms: new Date(2026, 11, 14, 10, 0).getTime(),
    services: [
      {
        name: "grpc.health.v1.Health",
        methods: [
          {
            name: "Check",
            path: "grpc.health.v1.Health/Check",
            kind: "unary",
            input: "grpc.health.v1.HealthCheckRequest",
            output: "grpc.health.v1.HealthCheckResponse",
          },
        ],
      },
      {
        name: "helloworld.Greeter",
        methods: [
          method("SayHello", "unary"),
          method("SayHelloStream", "server"),
          method("Collect", "client"),
          method("Chat", "bidi"),
        ],
      },
    ],
  };
}

export const SEARCH_SCHEMA = {
  type: "object",
  properties: {
    pattern: { type: "string" },
    contains: { type: "string" },
    limit: { type: "integer", default: 20 },
  },
  required: ["pattern"],
};

export function entry(
  name: string,
  description: string | null,
  patch: Json = {},
): Json {
  return {
    name,
    title: null,
    description,
    schema_json: null,
    uri: null,
    mime_type: null,
    destructive: false,
    read_only: false,
    ...patch,
  };
}

export function tools(): Json[] {
  return [
    entry("read_file", "Read a file under root", {
      read_only: true,
      schema_json: JSON.stringify({
        type: "object",
        properties: { path: { type: "string" } },
      }),
    }),
    entry("search_files", "Find files by glob and text", {
      schema_json: JSON.stringify(SEARCH_SCHEMA),
    }),
    entry("write_file", "Asks before writing", {
      destructive: true,
      schema_json: JSON.stringify({
        type: "object",
        properties: { path: { type: "string" } },
      }),
    }),
    entry("list_dir", "List a directory", {
      schema_json: JSON.stringify({ type: "object", properties: {} }),
    }),
    entry("echo_env", "Print an environment variable", {
      schema_json: JSON.stringify({
        type: "object",
        properties: { name: { type: "string" } },
      }),
    }),
    entry("slow", "Report progress for five seconds", {
      schema_json: JSON.stringify({ type: "object", properties: {} }),
    }),
  ];
}

export function resources(): Json[] {
  return [
    entry("file:///fixtures/readme.md", null, {
      uri: "file:///fixtures/readme.md",
      mime_type: "text/markdown",
    }),
    entry("file:///fixtures/dev.env.yaml", null, {
      uri: "file:///fixtures/dev.env.yaml",
      mime_type: "application/yaml",
    }),
    entry("file:///fixtures/logo.png", null, {
      uri: "file:///fixtures/logo.png",
      mime_type: "image/png",
    }),
  ];
}

export function prompts(): Json[] {
  return [
    entry("summarize", "Summarize a topic", {
      schema_json: JSON.stringify({
        type: "object",
        properties: { topic: { type: "string" } },
        required: ["topic"],
      }),
    }),
    entry("review", "Review a change", {
      schema_json: JSON.stringify({ type: "object", properties: {} }),
    }),
  ];
}

export const RESULT_JSON =
  '{\n  "content": [\n    {\n      "type": "text",\n      "text": "environments/dev.env.yaml\\nenvironments/prod.env.yaml"\n    }\n  ],\n  "isError": false\n}';

export function callResult(patch: Json = {}): Json {
  return {
    result_json: RESULT_JSON,
    is_error: false,
    input_required: false,
    elapsed_ms: 84,
    ...patch,
  };
}

export function server(): Json {
  return {
    era: "legacy",
    protocol_version: "2025-11-25",
    name: "files-mcp",
    version: "1.0.0",
    tools: true,
    resources: true,
    prompts: true,
    instructions: null,
  };
}

// ---------------------------------------------------------------- session events

const T0 = new Date(2026, 11, 14, 10, 0, 0, 0).getTime() * 1000;

export function message(
  seq: number,
  dir: "sent" | "received" | "info",
  kind: string,
  preview: string,
  atUs: number,
  rpc: Json = undefined,
): Json {
  const m: Json = {
    type: "message",
    seq,
    dir,
    at_unix_us: atUs,
    kind,
    preview,
    size: preview.length,
    sse_event: null,
    sse_id: null,
  };
  if (rpc !== undefined) m.rpc = rpc;
  return m;
}

export function grpcHandshake(): Json {
  return {
    sent: {
      method: "POST",
      url: "https://127.0.0.1:443/helloworld.Greeter/SayHelloStream",
      version: "HTTP/2.0",
      headers: [],
      body_size: 0,
    },
    status: 200,
    reason: "OK",
    headers: [["content-type", "application/grpc"]],
    timing: {
      dns_ms: 0,
      connect_ms: 1,
      tls_ms: 2,
      ttfb_ms: 3,
      download_ms: 0,
      total_ms: 6,
    },
    tls: null,
    subprotocol: null,
    warnings: [],
  };
}

/** The three replies of `SayHelloStream`, 400.4 ms apart. */
export function streamReplies(): Json[] {
  return [1, 2, 3].map((i) =>
    message(
      i,
      "received",
      "data",
      `{"message":"Hello Sendrook (${i})"}`,
      T0 + i * 400_400,
    ),
  );
}

export function grpcStatus(
  code = 0,
  name = "OK",
  msg = "",
  details: string | null = null,
): Json {
  return {
    type: "status",
    code,
    name,
    message: msg,
    trailers: [
      ["grpc-status", String(code)],
      ["x-served-by", "fixture"],
    ],
    details_json: details,
  };
}

export function closed(code: number | null = 0, by = "server"): Json {
  return { type: "closed", code, reason: null, by: { kind: by } };
}

/** JSON-RPC log of `Local tools`: 5 rpc rows and one stderr row. */
export function rpcRows(): Json[] {
  const rpc = (
    method: string | null,
    id: string | null,
    elapsed: number | null = null,
  ): Json => ({ method, id, elapsed_ms: elapsed, error_code: null });
  return [
    message(
      1,
      "sent",
      "rpc",
      '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}',
      T0,
      rpc("initialize", "1"),
    ),
    message(
      2,
      "received",
      "rpc",
      '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25"}}',
      T0 + 84_000,
      rpc(null, "1", 84),
    ),
    message(3, "info", "stderr", "files-mcp ready", T0 + 90_000),
    message(
      4,
      "sent",
      "rpc",
      '{"jsonrpc":"2.0","method":"notifications/initialized"}',
      T0 + 95_000,
      rpc("notifications/initialized", null),
    ),
    message(
      5,
      "sent",
      "rpc",
      '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}',
      T0 + 100_000,
      rpc("tools/list", "2"),
    ),
    message(
      6,
      "received",
      "rpc",
      '{"jsonrpc":"2.0","id":2,"result":{"tools":[]}}',
      T0 + 112_000,
      rpc(null, "2", 12),
    ),
  ];
}

// ---------------------------------------------------------------- world

const FIELD: Record<string, string> = {
  Kind: "kind",
  Grpc: "grpc",
  Mcp: "mcp",
  Url: "url",
  Headers: "headers",
  Method: "method",
  Name: "name",
  Body: "body",
  Auth: "auth",
  Settings: "settings",
  Description: "description",
  Params: "params",
  PathParams: "path_params",
  DisabledAutoHeaders: "disabled_auto_headers",
};

/** The Fixture GUI world: env `Local` active, every gRPC / MCP command answered. */
export function rpcWorld(
  patch: Partial<World> = {},
  requests: Record<string, Json> = rpcRequests(),
): Partial<World> {
  const tree = () => rpcTree(requests);
  const edited = new Set<string>();
  const draft = (id: string) => ({
    request: requests[id],
    dirty: edited.has(id),
    conflict: null,
  });
  const lists: Record<string, () => Json[]> = {
    tool: tools,
    resource: resources,
    prompt: prompts,
  };
  return {
    requests,
    settings: userSettings({ onboarding_seen: true }),
    envSnapshot: envSnapshot({
      environments: [
        environment(P.env, "Local", [
          variable("grpcHost", "127.0.0.1:50051"),
          variable("mcpUrl", "http://127.0.0.1:7300"),
          variable("who", "Sendrook"),
          variable("apiKey", "k-plain"),
        ]),
      ],
      active: P.env,
      revision: 1,
    }),
    ...patch,
    handlers: {
      workspace_open: () => ({ tree: tree(), warnings: [] }),
      workspace_tree: () => tree(),
      workspace_relative_path: (a: Json) =>
        String(a.path).replace(/^\/ws\//, ""),
      item_create: (a: Json) => {
        const kind = arg(a, "request_kind") ?? "http";
        const extra: Json = { kind };
        if (kind === "grpc") extra.grpc = { source: { type: "reflection" } };
        if (kind === "mcp")
          extra.mcp = { transport: { type: "stdio", command: "" } };
        requests[P.created] = request(
          P.created,
          a.name,
          kind === "http" ? "GET" : "POST",
          "",
          extra,
        );
        return [P.created, tree()];
      },
      request_get: (a: Json) => draft(a.id),
      request_edit: (a: Json) => {
        const [kind, value] = Object.entries(a.edit)[0] as [string, Json];
        const next = { ...requests[a.id] };
        const field = FIELD[kind];
        if (field) next[field] = value;
        if (kind === "Kind" && value === "grpc" && !next.grpc)
          next.grpc = { source: { type: "reflection" } };
        if (kind === "Kind" && value === "mcp" && !next.mcp)
          next.mcp = { transport: { type: "stdio", command: "" } };
        requests[a.id] = next;
        edited.add(a.id);
        return draft(a.id);
      },
      request_inherited_auth: () => ({ auth: { type: "none" }, owner: null }),
      grpc_services: () => services(),
      grpc_skeleton: () => SKELETON,
      mcp_list: (a: Json) => (lists[a.kind] ?? tools)(),
      mcp_call: () => callResult(),
      session_open: () => null,
      session_send: () => null,
      session_end: () => null,
      session_close: () => null,
      session_clear: () => null,
      session_message: () => ({
        format: "text",
        data: "",
        size: 0,
        truncated: false,
      }),
      ...(patch.handlers ?? {}),
    },
  };
}

export async function bootRpc(
  patch: Partial<World> = {},
  requests?: Record<string, Json>,
) {
  const booted = await bootWorkspace(rpcWorld(patch, requests));
  recordOrder();
  return booted;
}

// ---------------------------------------------------------------- IPC order

/** Commands and `listen` registrations in call order since `recordOrder` (`listen:<event>` for the latter). */
export const order: string[] = [];

function recordOrder() {
  order.length = 0;
  const internals = (window as Json).__TAURI_INTERNALS__;
  const invoke = internals.invoke;
  internals.invoke = (cmd: string, args: Json, ...rest: unknown[]) => {
    if (cmd === "plugin:event|listen") order.push(`listen:${args?.event}`);
    else if (!cmd.startsWith("plugin:")) order.push(cmd);
    return invoke(cmd, args, ...rest);
  };
}

/** `request_edit` calls carrying an edit of `kind` (`Kind`, `Grpc`, `Mcp`, …), in order. */
export function editsOf(kind: string): Json[] {
  return (calls("request_edit" as never) as Json[])
    .filter((c) => c.edit && kind in c.edit)
    .map((c) => c.edit[kind]);
}

/** Arguments of every `cmd` call, in order. */
export function callsOf(cmd: string): Json[] {
  return calls(cmd as never) as Json[];
}

// ---------------------------------------------------------------- DOM

/** Every element under `root` whose text, `aria-label` or `title` is `label` (buttons, tabs, radios first). */
export function labelled(root: ParentNode, label: string): HTMLElement {
  const all = Array.from(
    root.querySelectorAll<HTMLElement>(
      'button, [role="radio"], [role="tab"], [role="option"], [role="button"], [role="switch"], a',
    ),
  );
  const named = (e: HTMLElement) => [
    text(e),
    e.getAttribute("aria-label") ?? "",
    e.getAttribute("title") ?? "",
  ];
  const el =
    all.find((e) => named(e).includes(label)) ??
    all.find((e) => text(e).startsWith(label));
  if (!el)
    throw new Error(
      `no control "${label}" in ${text(root as Element).slice(0, 300)}`,
    );
  return el;
}

/** The input / textarea / select of a field (`el` itself or the one inside). */
export function inputIn(el: HTMLElement): HTMLInputElement {
  const i = (
    el.matches("input, textarea, select")
      ? el
      : el.querySelector("input, textarea, select")
  ) as HTMLInputElement | null;
  if (!i) throw new Error(`${el.dataset.testid} has no input`);
  return i;
}

/** Types `value` into the input of `el`. */
export async function fill(el: HTMLElement, value: string): Promise<void> {
  const field = inputIn(el);
  field.focus();
  await fireEvent.input(field, { target: { value } });
  await fireEvent.change(field, { target: { value } });
}

/** Texts of every CodeMirror document under `root`. */
export async function cmTexts(root: HTMLElement): Promise<string[]> {
  const { EditorView } = await import("@codemirror/view");
  return Array.from(root.querySelectorAll<HTMLElement>(".cm-editor")).map(
    (dom) => EditorView.findFromDOM(dom)?.state.doc.toString() ?? "",
  );
}

export async function emitAll(tab: string, events: Json[]): Promise<void> {
  for (const e of events) await emitEvent(`session://${tab}`, e);
  await settle();
}

/** Opens `id` and clicks `button` (Invoke / Connect); returns the tab id `session_open` got. */
export async function startSession(
  id: string,
  button: string,
): Promise<string> {
  await openRequest(id, true);
  const before = callCount("session_open");
  await fireEvent.click(await find(button));
  await waitFor(() => expect(callCount("session_open")).toBe(before + 1));
  return arg(lastCall("session_open"), "tab_id") as string;
}

/** The services aside, with the services loaded (clicks `grpc-services-load` when it shows). */
export async function servicesAside(): Promise<HTMLElement> {
  const aside = await find("grpc-services");
  const load = one("grpc-services-load", aside) ?? one("grpc-services-load");
  if (load && byTestId("grpc-method-row").length === 0)
    await fireEvent.click(load);
  await waitFor(() =>
    expect(byTestId("grpc-method-row").length).toBeGreaterThan(0),
  );
  return aside;
}

/** The method row whose text holds `name` as a word. */
export function methodRow(name: string): HTMLElement {
  const row = byTestId("grpc-method-row").find((r) =>
    text(r).split(/\s+/).includes(name),
  );
  if (!row)
    throw new Error(
      `no method row ${name} in ${byTestId("grpc-method-row").map(text).join(" | ")}`,
    );
  return row;
}

/** `Local tools` connected and ready; returns its tab. */
export async function readyLocalTools(): Promise<string> {
  const tab = await startSession(P.localTools, "mcp-connect");
  await emitAll(tab, [{ type: "ready", server: server() }]);
  await waitFor(() => expect(byTestId("mcp-entry").length).toBeGreaterThan(0));
  return tab;
}

export function mcpEntry(name: string): HTMLElement {
  const row = byTestId("mcp-entry").find((r) => text(r).includes(name));
  if (!row)
    throw new Error(
      `no entry ${name} in ${byTestId("mcp-entry").map(text).join(" | ")}`,
    );
  return row;
}
