// The request pane of a gRPC request: the request line (badge, URL, method pop-up, Invoke), the
// descriptor source (Reflection / .proto files), the Services aside, the Message / Metadata / Auth
// tabs with Fill with example, the results (Messages, Trailers, Timeline), the status pill and the
// composer of client / bidi streams. The session events arrive on `session://<tab>`.
//
// Clause → test:
//   AC-20.a Services aside, select a method   ac20_a_*
//   AC-20.b Load services, cache, Refetch     ac20_b_*
//   AC-20.c source Reflection / .proto files  ac20_c_*
//   AC-20.d Message / Metadata / Auth, Fill   ac20_d_*
//   AC-20.e Invoke, Mod+Enter, Mod+.          ac20_e_*
//   AC-20.f Messages / Trailers / status      ac20_f_*
//   AC-20.g composer, End stream              ac20_g_*
//   AC-20.h error status                      ac20_h_*
//   AC-22.c Vietnamese                        ac22_c_*
//   AC-22.d badge tooltip, icon buttons       ac22_d_*
//
// UI strings are looked up with `tr(lang, key)` of the `grpc.ftl` keys of the gRPC editor;
// literal Vietnamese tab names come from the AC-22 example.
// Test ids (`grpc-*`, `grpc-method-row` with `aria-current="true"`, `message-log` with
// `data-variant`, `message-log-row` with `data-seq`) come from "Hợp đồng chung — UI" in the spec.

import { EditorView } from "@codemirror/view";
import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { get } from "svelte/store";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  arg,
  bootWorkspace,
  callCount,
  calls,
  emitEvent,
  kv,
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

const id = (s: string) => `01HXGRPCED${s}`.padEnd(26, "0");
const PROTOCOLS = id("C1");
const GREETER = id("R1");
const FRESH = id("R2");
const PROTO = id("R3");

const GREETER_URL = "grpcs://{{grpcHost}}:443";
const MESSAGE = '{\n  "name": "Sendrook",\n  "times": 3\n}';
const SKELETON = '{\n  "name": "",\n  "times": 0\n}';

const method = (
  service: string,
  name: string,
  kind: "unary" | "server" | "client" | "bidi",
  input: string,
) => ({
  name,
  path: `${service}/${name}`,
  kind,
  input,
  output: "helloworld.HelloReply",
});

/** `grpc_services` result (`GrpcServices`): the Greeter of AC-20.a and a health service. */
const SERVICES = {
  fetched_unix_ms: new Date(2026, 11, 14, 9, 0).getTime(),
  services: [
    {
      name: "grpc.health.v1.Health",
      methods: [
        method(
          "grpc.health.v1.Health",
          "Check",
          "unary",
          "grpc.health.v1.HealthCheckRequest",
        ),
      ],
    },
    {
      name: "helloworld.Greeter",
      methods: [
        method(
          "helloworld.Greeter",
          "SayHello",
          "unary",
          "helloworld.HelloRequest",
        ),
        method(
          "helloworld.Greeter",
          "SayHelloStream",
          "server",
          "helloworld.HelloRequest",
        ),
        method("helloworld.Greeter", "Chat", "bidi", "helloworld.HelloRequest"),
      ],
    },
  ],
};
const greeter = SERVICES.services[1];
const pathOf = (name: string) =>
  greeter.methods.find((m) => m.name === name)!.path;

function requests(): Record<string, Json> {
  const grpc = (rid: string, name: string, spec: Json, patch: Json = {}) =>
    request(rid, name, "POST", GREETER_URL, {
      kind: "grpc",
      grpc: spec,
      ...patch,
    });
  return {
    [GREETER]: grpc(
      GREETER,
      "Greeter.SayHello",
      {
        source: { type: "reflection" },
        method: pathOf("SayHelloStream"),
        message: MESSAGE,
      },
      { headers: [kv("x-trace", "t1"), kv("x-tenant", "cv")] },
    ),
    [FRESH]: grpc(FRESH, "Fresh", {
      source: { type: "reflection" },
      method: pathOf("SayHello"),
      message: MESSAGE,
    }),
    [PROTO]: grpc(PROTO, "From protos", {
      source: { type: "proto", files: ["protos/hello.proto"] },
      method: pathOf("SayHello"),
      message: MESSAGE,
    }),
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
  name: "proto-api",
  read_only: false,
  nodes: [
    {
      id: PROTOCOLS,
      kind: "Collection",
      name: "Protocols",
      method: null,
      url: null,
      request_kind: null,
      children: [GREETER, FRESH, PROTO].map((k) => leaf(requests()[k])),
    },
  ],
};

/** Listener counts on `session://<tab>` seen by each `session_open`. */
let heardAtOpen: number[] = [];

/** Serves the requests and applies `RequestEdit::Grpc` / `Headers` to the drafts, like the engine. */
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
        if (kind === "Grpc") drafts[a.id] = { ...prev, grpc: value };
        else if (kind === "Headers") drafts[a.id] = { ...prev, headers: value };
        else drafts[a.id] = prev;
        return draft(a.id);
      },
      grpc_services: () => SERVICES,
      grpc_skeleton: () => SKELETON,
      session_open: (a: Json) => {
        heardAtOpen.push(
          listenerTargets(`session://${arg(a, "tab_id")}`).length,
        );
        return null;
      },
      session_close: () => null,
      session_send: () => null,
      session_end: () => null,
      session_clear: () => null,
      session_message: () => ({
        format: "text",
        data: "",
        size: 0,
        truncated: false,
      }),
      ...handlers,
    },
  });
  await executeCommand("expand-all");
  await waitFor(() =>
    expect(
      document.querySelector(`[data-testid="tree-row"][data-id="${GREETER}"]`),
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

/** Opens `rid` pinned and returns its gRPC editor once shown. */
async function editorOf(rid: string): Promise<HTMLElement> {
  await openRequest(rid, true);
  return find("grpc-editor");
}

/**
 * The deepest element under `root` reading `label` (as text, `aria-label` or `title`); a click on it
 * reaches the control that holds it.
 */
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

/** The option of segmented control `testid` reading the English value of Fluent `key`. */
function option(testid: string, key: string): Promise<HTMLElement> {
  const label = tr("en", key);
  return waitFor(
    () =>
      labelled(one(testid) ?? document.createElement("div"), label) ??
      Promise.reject(new Error(`${testid} has no option ${label}`)),
  );
}

/**
 * The Services row of method `name` with its kind tag (AC-20.a: "hàng `unary SayHello`"; tag text =
 * Fluent `grpc-kind-<kind>`).
 */
function methodRow(
  root: ParentNode,
  kind: "unary" | "server" | "client" | "bidi",
  name: string,
  lang = "en",
): HTMLElement | undefined {
  const tag = tr(lang, `grpc-kind-${kind}`);
  const re = new RegExp(`${tag}\\s*${name}(?![A-Za-z])`);
  return all("grpc-method-row", root).find((r) => re.test(textOf(r)));
}

/** Shows the services of the open request: Load services when none are shown yet. */
async function servicesShown(el: HTMLElement): Promise<HTMLElement> {
  const aside = await find("grpc-services", el);
  await waitFor(() =>
    expect(
      one("grpc-services-load", el) ?? one("grpc-method-row", el),
    ).not.toBeNull(),
  );
  const load = one("grpc-services-load", el);
  if (load && all("grpc-method-row", el).length === 0)
    await fireEvent.click(load);
  await waitFor(() => expect(methodRow(el, "unary", "SayHello")).toBeDefined());
  return aside;
}

function grpcEdits(rid: string): Json[] {
  return (calls("request_edit") as Json[]).filter(
    (a) => arg(a, "id") === rid && a.edit && "Grpc" in a.edit,
  );
}
const lastGrpcEdit = (rid: string) => grpcEdits(rid).at(-1)?.edit.Grpc;

/** What the `grpc-method` PopUp shows: the chosen option of a select, else its text. */
function shownMethod(el: HTMLElement): string[] {
  const host = one("grpc-method", el);
  if (!host) return [];
  const select =
    host instanceof HTMLSelectElement ? host : host.querySelector("select");
  return select
    ? [select.value, select.selectedOptions[0]?.textContent?.trim() ?? ""]
    : [textOf(host)];
}
const showsMethod = (el: HTMLElement, name: string) =>
  shownMethod(el).some((v) =>
    new RegExp(`(^|[/.\\s])${name}(?![A-Za-z])`).test(v),
  );

/** The code editors under `root`. */
function viewsIn(root: ParentNode): EditorView[] {
  return Array.from(root.querySelectorAll<HTMLElement>("[contenteditable]"))
    .map((e) => EditorView.findFromDOM(e))
    .filter((v): v is EditorView => v !== null);
}

/** The text field of `root`: a plain field or a code editor. */
function fieldIn(root: HTMLElement): {
  el: HTMLElement;
  set(text: string): Promise<void>;
} {
  const plain =
    root instanceof HTMLTextAreaElement || root instanceof HTMLInputElement
      ? root
      : root.querySelector<HTMLTextAreaElement | HTMLInputElement>(
          "textarea, input",
        );
  if (plain) {
    return {
      el: plain,
      async set(text) {
        plain.focus();
        await fireEvent.input(plain, { target: { value: text } });
      },
    };
  }
  const view = viewsIn(root)[0];
  if (!view) throw new Error("no text field");
  return {
    el: view.contentDOM,
    async set(text) {
      view.focus();
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: text },
      });
      await settle(0);
    },
  };
}

const T0 = new Date(2026, 11, 14, 9, 30, 0, 0).getTime();
/** A received gRPC message `n`, `offsetUs` after `T0`. */
function data(n: number, offsetUs: number): Json {
  const preview = `{"message":"Hello Sendrook (${n})"}`;
  return {
    type: "message",
    seq: n,
    dir: "received",
    at_unix_us: T0 * 1000 + offsetUs,
    kind: "data",
    preview,
    size: preview.length,
    sse_event: null,
    sse_id: null,
  };
}

function handshake(): Json {
  return {
    sent: {
      method: "POST",
      url: "https://grpc.cv.local/helloworld.Greeter/SayHelloStream",
      version: "HTTP/2",
      headers: [],
      body_size: 0,
    },
    status: 200,
    reason: "OK",
    headers: [["content-type", "application/grpc"]],
    timing: { dns: 0, connect: 0, tls: 0, ttfb: 0, download: 0, total: 0 },
    tls: null,
    subprotocol: null,
    warnings: [],
    // `SessionHandshake.at_unix_us`: the handshake completed at T0 (same clock as messages).
    at_unix_us: T0 * 1000,
  };
}

const emit = (tab: string, event: Json) => emitEvent(`session://${tab}`, event);

/** Invokes the shown request with its Invoke button; returns the tab. */
async function invoke(el: HTMLElement): Promise<string> {
  const tab = activeTab();
  await fireEvent.click(await find("grpc-invoke", el));
  await waitFor(() => expect(callCount("session_open")).toBeGreaterThan(0));
  return tab;
}

const logRows = () => all("message-log-row");
const logRow = (n: number) =>
  logRows().find((r) => Number(r.dataset.seq) === n);

beforeEach(() => {
  setLang("en");
});

afterEach(() => {
  vi.restoreAllMocks();
  cleanup();
  setLang("en");
});

describe("request line", () => {
  it("ac22_d_the_line_shows_the_grpc_kind_pop_up_the_url_title_the_method_and_invoke", async () => {
    await boot();
    const el = await editorOf(GREETER);
    // The line starts with the kind pop-up on gRPC (`request-kind-grpc`), as in the mockup.
    const kind = await find("grpc-kind", el);
    expect(faceLabel(kind)).toBe(tr("en", "request-kind-grpc"));
    expect((await find("grpc-url", el)).getAttribute("title")).toBe(
      GREETER_URL,
    );
    expect(one("grpc-method", el)).not.toBeNull();
    expect(showsMethod(el, "SayHelloStream")).toBe(true);
    expect(textOf(await find("grpc-invoke", el))).toContain(
      tr("en", "grpc-invoke"),
    );
  });

  it("the kind pop-up switches the request back to HTTP", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await choose(await find("grpc-kind", el), tr("en", "request-kind-http"));
    await waitFor(() =>
      expect(calls("request_edit")).toContainEqual(
        expect.objectContaining({ id: GREETER, edit: { Kind: "http" } }),
      ),
    );
  });

  it("ac22_d_icon_only_buttons_of_the_editor_have_an_aria_label", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await find("grpc-invoke", el);
    await servicesShown(el);
    const bare = Array.from(
      el.querySelectorAll<HTMLElement>('button, [role="button"]'),
    ).filter((b) => textOf(b) === "" && !b.getAttribute("aria-label")?.trim());
    expect(bare).toEqual([]);
  });
});

describe("services", () => {
  it("ac20_b_services_load_once_without_refresh_stay_cached_and_refetch_asks_with_refresh", async () => {
    await boot();
    const asked = () =>
      (calls("grpc_services") as Json[]).filter((a) => arg(a, "id") === FRESH);
    let el = await editorOf(FRESH);
    await find("grpc-services", el);
    // No services yet → `grpc-services-load` (Fluent `grpc-services-load`) asks `grpc_services(id, false)`.
    await waitFor(() =>
      expect(
        one("grpc-services-load", el) ?? one("grpc-method-row", el),
      ).not.toBeNull(),
    );
    const load = one("grpc-services-load", el);
    if (load && all("grpc-method-row", el).length === 0) {
      expect(textOf(load)).toContain(tr("en", "grpc-services-load"));
      await fireEvent.click(load);
    }
    await waitFor(() =>
      expect(methodRow(el, "unary", "SayHello")).toBeDefined(),
    );
    await settle();
    expect(asked().map((a) => arg(a, "refresh"))).toEqual([false]);

    // Services are cached by request id: closing and re-opening the request asks nothing more.
    await executeCommand("close-tab");
    el = await editorOf(FRESH);
    await servicesShown(el);
    await settle();
    expect(asked()).toHaveLength(1);

    // Refetch: Fluent key `grpc-services-refetch` (spec, "Khoá Fluent của editor gRPC" block quoting
    // `locales/en/grpc.ftl`), shown as text, `aria-label` or `title`.
    const refetch = labelled(el, tr("en", "grpc-services-refetch"));
    expect(refetch).toBeDefined();
    await fireEvent.click(refetch!);
    await waitFor(() => expect(asked()).toHaveLength(2));
    expect(arg(asked()[1], "refresh")).toBe(true);
  });

  it("ac20_a_the_aside_lists_each_service_with_its_methods_tagged_by_kind", async () => {
    await boot();
    const el = await editorOf(GREETER);
    const aside = await servicesShown(el);
    expect(textOf(aside)).toContain(tr("en", "grpc-services"));
    expect(
      all("grpc-service", el).some((s) =>
        textOf(s).includes("helloworld.Greeter"),
      ),
    ).toBe(true);
    expect(methodRow(el, "unary", "SayHello")).toBeDefined();
    expect(methodRow(el, "server", "SayHelloStream")).toBeDefined();
    expect(methodRow(el, "bidi", "Chat")).toBeDefined();
    // The request's method is the selected row.
    expect(
      methodRow(el, "server", "SayHelloStream")!.getAttribute("aria-current"),
    ).toBe("true");
    expect(
      methodRow(el, "unary", "SayHello")!.getAttribute("aria-current"),
    ).not.toBe("true");
  });

  it("ac20_a_selecting_a_row_edits_the_grpc_method_and_the_pop_up_follows", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await servicesShown(el);
    await fireEvent.click(methodRow(el, "unary", "SayHello")!);
    await waitFor(() =>
      expect(lastGrpcEdit(GREETER)?.method).toBe(pathOf("SayHello")),
    );
    // `{Grpc: {.., method}}`: the rest of the block is kept.
    expect(lastGrpcEdit(GREETER)).toEqual(
      expect.objectContaining({
        source: { type: "reflection" },
        message: MESSAGE,
      }),
    );
    await waitFor(() =>
      expect(
        methodRow(el, "unary", "SayHello")!.getAttribute("aria-current"),
      ).toBe("true"),
    );
    expect(
      methodRow(el, "server", "SayHelloStream")!.getAttribute("aria-current"),
    ).not.toBe("true");
    await waitFor(() => expect(showsMethod(el, "SayHello")).toBe(true));
  });

  it("ac20_a_a_message_typed_while_a_method_pick_is_in_flight_keeps_the_picked_method", async () => {
    const drafts: Record<string, Json> = {};
    let release!: () => void;
    const held = new Promise<void>((r) => (release = r));
    await boot({
      // The method pick answers late; every edit is applied like the engine does.
      request_edit: async (a: Json) => {
        const prev = drafts[a.id] ?? requests()[a.id];
        const grpc = a.edit.Grpc as Json | undefined;
        if (grpc?.method === pathOf("SayHello") && grpc.message === MESSAGE)
          await held;
        if (grpc) drafts[a.id] = { ...prev, grpc };
        return {
          request: drafts[a.id] ?? prev,
          dirty: Boolean(drafts[a.id]),
          conflict: null,
        };
      },
    });
    const el = await editorOf(GREETER);
    await servicesShown(el);
    await waitFor(() =>
      expect(viewsIn(el).some((v) => v.state.doc.toString() === MESSAGE)).toBe(
        true,
      ),
    );
    await fireEvent.click(methodRow(el, "unary", "SayHello")!);
    const view = viewsIn(el).find((v) => v.state.doc.toString() === MESSAGE)!;
    const typed = '{\n  "name": "Edited"\n}';
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: typed },
    });
    // Past the message debounce while the pick is still unanswered.
    await settle(500);
    release();
    await waitFor(() => expect(lastGrpcEdit(GREETER)?.message).toBe(typed));
    expect(lastGrpcEdit(GREETER)?.method).toBe(pathOf("SayHello"));
  });
});

describe("source", () => {
  it("ac20_c_the_proto_files_option_edits_the_source_to_proto", async () => {
    await boot();
    await editorOf(GREETER);
    await fireEvent.click(await option("grpc-source", "grpc-source-proto"));
    await waitFor(() =>
      expect(lastGrpcEdit(GREETER)?.source?.type).toBe("proto"),
    );
    expect(lastGrpcEdit(GREETER)).toEqual(
      expect.objectContaining({
        method: pathOf("SayHelloStream"),
        message: MESSAGE,
      }),
    );
  });

  it("ac20_c_the_reflection_option_edits_the_source_to_reflection", async () => {
    await boot();
    await editorOf(PROTO);
    await fireEvent.click(
      await option("grpc-source", "grpc-source-reflection"),
    );
    await waitFor(() =>
      expect(lastGrpcEdit(PROTO)?.source).toEqual({ type: "reflection" }),
    );
  });

  it("ac20_c_add_proto_picks_a_file_makes_it_workspace_relative_and_adds_it", async () => {
    await boot({
      "plugin:dialog|open": () => "/ws/protos/a.proto",
      workspace_relative_path: (a: Json) => {
        if (a.path !== "/ws/protos/a.proto")
          throw new Error(`unexpected ${a.path}`);
        return "protos/a.proto";
      },
    });
    const el = await editorOf(PROTO);
    await waitFor(() =>
      expect(
        all("grpc-proto-file", el).some((f) =>
          textOf(f).includes("protos/hello.proto"),
        ),
      ).toBe(true),
    );
    const add = await find("grpc-proto-add", el);
    expect(textOf(add)).toContain(tr("en", "grpc-proto-add"));
    await fireEvent.click(add);
    await waitFor(() =>
      expect(callCount("workspace_relative_path")).toBeGreaterThan(0),
    );
    expect(lastCall("workspace_relative_path").path).toBe("/ws/protos/a.proto");
    await waitFor(() =>
      expect(lastGrpcEdit(PROTO)?.source).toEqual(
        expect.objectContaining({
          type: "proto",
          files: expect.arrayContaining([
            "protos/hello.proto",
            "protos/a.proto",
          ]),
        }),
      ),
    );
    await waitFor(() =>
      expect(
        all("grpc-proto-file", el).some((f) =>
          textOf(f).includes("protos/a.proto"),
        ),
      ).toBe(true),
    );
  });
});

describe("message", () => {
  it("ac20_d_the_message_tab_holds_the_json_in_a_code_editor_and_the_footer_names_the_input_type", async () => {
    await boot();
    const el = await editorOf(GREETER);
    expect(textOf(await find("grpc-tab-message", el))).toContain(
      tr("en", "grpc-tab-message"),
    );
    expect(one("grpc-tab-auth", el)).not.toBeNull();
    await waitFor(() =>
      expect(viewsIn(el).some((v) => v.state.doc.toString() === MESSAGE)).toBe(
        true,
      ),
    );
    await servicesShown(el);
    await waitFor(() =>
      expect(textOf(one("grpc-message-type", el))).toContain(
        "HelloRequest · generated from schema",
      ),
    );
  });

  it("ac20_d_fill_with_example_asks_grpc_skeleton_and_replaces_the_message", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await servicesShown(el);
    const fill = await find("grpc-fill-example", el);
    expect(textOf(fill)).toContain(tr("en", "grpc-fill-example"));
    await fireEvent.click(fill);
    await waitFor(() => expect(callCount("grpc_skeleton")).toBeGreaterThan(0));
    expect(arg(lastCall("grpc_skeleton"), "id")).toBe(GREETER);
    expect(arg(lastCall("grpc_skeleton"), "method")).toBe(
      pathOf("SayHelloStream"),
    );
    await waitFor(() => expect(lastGrpcEdit(GREETER)?.message).toBe(SKELETON));
    await waitFor(() =>
      expect(viewsIn(el).some((v) => v.state.doc.toString() === SKELETON)).toBe(
        true,
      ),
    );
  });

  it("ac20_d_the_metadata_tab_counts_and_shows_the_headers", async () => {
    await boot();
    const el = await editorOf(GREETER);
    const tab = await find("grpc-tab-metadata", el);
    expect(textOf(tab)).toMatch(
      new RegExp(`${tr("en", "grpc-tab-metadata")}\\s*2`),
    );
    await fireEvent.click(tab);
    // The header table shows each header name and value, as text or as field values.
    const shown = () => [
      textOf(el),
      ...Array.from(
        el.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(
          "input, textarea",
        ),
      ).map((f) => f.value),
    ];
    await waitFor(() => {
      for (const want of ["x-trace", "t1", "x-tenant", "cv"])
        expect(shown().some((t) => t.includes(want))).toBe(true);
    });
  });
});

describe("invoke", () => {
  it("ac20_e_invoke_listens_on_the_session_channel_before_session_open", async () => {
    await boot();
    const el = await editorOf(GREETER);
    const tab = await invoke(el);
    expect(arg(lastCall("session_open"), "tab_id")).toBe(tab);
    expect(arg(lastCall("session_open"), "id")).toBe(GREETER);
    expect(heardAtOpen[0]).toBeGreaterThan(0);
  });

  it("ac20_e_mod_enter_invokes_and_mod_period_closes_the_session", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await find("grpc-invoke", el);
    const tab = activeTab();
    press("Enter", { mod: true });
    await waitFor(() => expect(callCount("session_open")).toBeGreaterThan(0));
    expect(arg(lastCall("session_open"), "id")).toBe(GREETER);
    expect(heardAtOpen[0]).toBeGreaterThan(0);
    await emit(tab, { type: "open", handshake: handshake() });
    press(".", { mod: true });
    await waitFor(() => expect(callCount("session_close")).toBeGreaterThan(0));
    expect(arg(lastCall("session_close"), "tab_id")).toBe(tab);
  });
});

describe("results", () => {
  it("ac20_f_messages_log_trailers_and_the_ok_status_with_its_duration", async () => {
    await boot();
    const el = await editorOf(GREETER);
    const tab = await invoke(el);
    // Open at T0 (`handshake.at_unix_us`); the status 1.2 s later (top-level `at_unix_us`).
    // AC-20.f: duration = status `at_unix_us` − Open `at_unix_us`.
    await emit(tab, { type: "open", handshake: handshake() });
    // `+ms` = delta of `at_unix_us` with the row before, rounded: 402 (message 1 after Open, as in
    // the Fixture GUI row `1 {"message":"Hello Sendrook (1)"} 402`), then 400.4 → 400, 397.6 → 398.
    await emit(tab, data(1, 402_000));
    await emit(tab, data(2, 802_400));
    await emit(tab, data(3, 1_200_000));
    const details = '{"retry":{"after":"1s"}}';
    await emit(tab, {
      type: "status",
      code: 0,
      name: "OK",
      message: "",
      trailers: [
        ["grpc-status", "0"],
        ["x-served-by", "edge-1"],
      ],
      details_json: details,
      at_unix_us: T0 * 1000 + 1_200_000,
    });
    await emit(tab, {
      type: "closed",
      code: 0,
      reason: null,
      by: { kind: "server" },
    });

    const log = await find("message-log", el);
    expect(log.dataset.variant).toBe("grpc");
    await waitFor(() => expect(logRow(3)).toBeDefined());
    expect(textOf(logRow(1))).toContain('{"message":"Hello Sendrook (1)"}');
    expect(textOf(logRow(1))).toMatch(/(^|\D)402(\D|$)/);
    expect(textOf(logRow(2))).toMatch(/(^|\D)400(\D|$)/);
    expect(textOf(logRow(3))).toMatch(/(^|\D)398(\D|$)/);
    expect(textOf(await find("grpc-tab-messages", el))).toMatch(
      new RegExp(`${tr("en", "grpc-tab-messages")}\\s*3`),
    );
    expect(one("grpc-tab-timeline", el)).not.toBeNull();
    await waitFor(() =>
      expect(textOf(one("grpc-status", el))).toContain(
        tr("en", "grpc-status", { name: "OK", code: 0 }),
      ),
    );
    // Duration in seconds, 1 decimal, through `Intl.NumberFormat` of the locale.
    const seconds = new Intl.NumberFormat("en", {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1,
    }).format(1.2);
    expect(textOf(one("grpc-status", el))).toContain(`${seconds} s`);

    await fireEvent.click(await find("grpc-tab-trailers", el));
    const trailers = await find("grpc-trailers", el);
    // Trailers tab: the status (name and code), the trailers and the details.
    expect(textOf(trailers)).toMatch(/(^|\W)OK(\W|$)/);
    expect(textOf(trailers)).toMatch(/(^|\D)0(\D|$)/);
    expect(textOf(trailers)).toContain("grpc-status");
    expect(textOf(trailers)).toContain("x-served-by");
    expect(textOf(trailers)).toContain("edge-1");
    // `details_json` pretty-printed (whitespace-insensitive).
    expect(textOf(trailers)).toContain(
      JSON.stringify(JSON.parse(details), null, 2).replace(/\s+/g, " "),
    );
  });

  it("ac20_h_an_error_status_shows_its_name_and_code_and_the_server_message_verbatim", async () => {
    await boot();
    const el = await editorOf(GREETER);
    const tab = await invoke(el);
    await emit(tab, { type: "open", handshake: handshake() });
    await emit(tab, {
      type: "status",
      code: 3,
      name: "INVALID_ARGUMENT",
      message: "name must not be fail",
      trailers: [
        ["grpc-status", "3"],
        ["grpc-message", "name must not be fail"],
      ],
      details_json: null,
    });
    await waitFor(() =>
      expect(textOf(one("grpc-status", el))).toContain("INVALID_ARGUMENT (3)"),
    );
    expect(textOf(el)).toContain("name must not be fail");
  });
});

describe("streams", () => {
  it("ac20_g_unary_and_server_methods_have_no_composer_and_bidi_shows_it", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await servicesShown(el);
    await settle();
    expect(one("grpc-composer", el)).toBeNull();
    expect(one("grpc-end-stream", el)).toBeNull();
    await fireEvent.click(methodRow(el, "unary", "SayHello")!);
    await waitFor(() =>
      expect(lastGrpcEdit(GREETER)?.method).toBe(pathOf("SayHello")),
    );
    await settle();
    expect(one("grpc-composer", el)).toBeNull();
    await fireEvent.click(methodRow(el, "bidi", "Chat")!);
    await waitFor(() =>
      expect(lastGrpcEdit(GREETER)?.method).toBe(pathOf("Chat")),
    );
    await find("grpc-composer", el);
    expect(one("grpc-end-stream", el)).not.toBeNull();
  });

  it("ac20_g_send_writes_json_on_the_session_and_end_stream_half_closes", async () => {
    await boot();
    const el = await editorOf(GREETER);
    await servicesShown(el);
    await fireEvent.click(methodRow(el, "bidi", "Chat")!);
    const composer = await find("grpc-composer", el);
    const tab = await invoke(el);
    await emit(tab, { type: "open", handshake: handshake() });

    await fieldIn(composer).set('{"name":"an"}');
    const send = await find("grpc-send", el);
    expect(textOf(send)).toContain(tr("en", "grpc-send"));
    await fireEvent.click(send);
    await waitFor(() => expect(callCount("session_send")).toBeGreaterThan(0));
    // `session_send(tab, OutgoingMessage {format, text})` with the JSON format.
    expect(arg(lastCall("session_send"), "tab_id")).toBe(tab);
    expect(lastCall("session_send").message).toEqual({
      format: "json",
      text: '{"name":"an"}',
    });

    const end = await find("grpc-end-stream", el);
    expect(textOf(end)).toContain(tr("en", "grpc-end-stream"));
    await fireEvent.click(end);
    await waitFor(() => expect(callCount("session_end")).toBeGreaterThan(0));
    expect(arg(lastCall("session_end"), "tab_id")).toBe(tab);
  });
});

describe("Vietnamese", () => {
  it("ac22_c_fluent_labels_of_the_grpc_editor_read_in_vietnamese_and_server_names_stay", async () => {
    await boot();
    setLang("vi");
    const el = await editorOf(GREETER);
    // AC-22 "Ví dụ: `vi` → tab `Tin nhắn`, `Siêu dữ liệu`".
    await waitFor(() =>
      expect(textOf(one("grpc-tab-message", el))).toContain("Tin nhắn"),
    );
    expect(textOf(one("grpc-tab-metadata", el))).toContain("Siêu dữ liệu");

    // AC-22.c (automatic part): every tab, button and column label with a `grpc.ftl` key shows
    // `tr('vi', key)`; the element carries the key's test id where the contract lists one.
    const reads = (e: Element | null, label: string) =>
      Boolean(e) &&
      (textOf(e).includes(label) ||
        e!.getAttribute("aria-label") === label ||
        e!.getAttribute("title") === label);
    const keyed = (key: string, args: Record<string, string | number> = {}) =>
      expect(reads(one(key, el), tr("vi", key, args)), key).toBe(true);

    await waitFor(() =>
      expect(
        one("grpc-services-load", el) ?? one("grpc-method-row", el),
      ).not.toBeNull(),
    );
    const load = one("grpc-services-load", el);
    if (load && all("grpc-method-row", el).length === 0) {
      keyed("grpc-services-load");
      await fireEvent.click(load);
    }
    // Service and method names are not translated; the kind tags are (`grpc-kind-*`).
    await waitFor(() =>
      expect(methodRow(el, "server", "SayHelloStream", "vi")).toBeDefined(),
    );
    expect(methodRow(el, "unary", "SayHello", "vi")).toBeDefined();
    expect(methodRow(el, "bidi", "Chat", "vi")).toBeDefined();
    expect(textOf(one("grpc-services", el))).toContain("helloworld.Greeter");

    for (const key of [
      "grpc-invoke",
      "grpc-services",
      "grpc-tab-message",
      "grpc-tab-metadata",
      "grpc-tab-auth",
      "grpc-fill-example",
    ])
      keyed(key);
    await waitFor(() => keyed("grpc-message-type", { type: "HelloRequest" }));
    for (const key of ["grpc-source-reflection", "grpc-source-proto"])
      expect(labelled(one("grpc-source")!, tr("vi", key)), key).toBeDefined();
    expect(
      labelled(el, tr("vi", "grpc-services-refetch")),
      "grpc-services-refetch",
    ).toBeDefined();

    // Composer of a bidi method, then the result tabs of a call.
    await fireEvent.click(methodRow(el, "bidi", "Chat", "vi")!);
    await find("grpc-composer", el);
    keyed("grpc-send");
    keyed("grpc-end-stream");
    const tab = await invoke(el);
    await emit(tab, { type: "open", handshake: handshake() });
    await find("grpc-tab-messages", el);
    for (const key of [
      "grpc-tab-messages",
      "grpc-tab-trailers",
      "grpc-tab-timeline",
    ])
      keyed(key);

    // `.proto files` mode: Add .proto….
    await fireEvent.click(
      labelled(one("grpc-source")!, tr("vi", "grpc-source-proto"))!,
    );
    await find("grpc-proto-add", el);
    keyed("grpc-proto-add");
  });
});
