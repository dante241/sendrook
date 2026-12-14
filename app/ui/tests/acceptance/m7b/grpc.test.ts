// The gRPC editor of `Greeter.SayHello` (Fixture GUI): the Services aside and method pop-up, the source
// switch and .proto files, the Message / Metadata / Auth tabs and Fill with example, Invoke and ⌘. over
// `session://<tab>` events, the Messages / Trailers / Timeline results with the status pill, and the
// composer of client / bidi methods.
//
// | Clause      | Tests |
// | AC-20.a–h   | ac20_* |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { press, tr } from "../harness";
import { isOn, selectIn } from "../m7a/helpers";
import {
  CHAT_METHOD,
  P,
  SKELETON,
  STREAM_METHOD,
  arg,
  bootRpc,
  byTestId,
  callCount,
  callsOf,
  closed,
  cmTexts,
  editsOf,
  emitAll,
  find,
  grpcHandshake,
  grpcStatus,
  labelled,
  lastCall,
  methodRow,
  one,
  openRequest,
  order,
  servicesAside,
  settle,
  startSession,
  streamReplies,
  text,
} from "./helpers";

const dialog = vi.hoisted(() => ({ open: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => dialog);

beforeEach(() => {
  dialog.open.mockReset();
  dialog.save.mockReset();
});

afterEach(async () => {
  cleanup();
  await settle(30);
});

/** `Greeter.SayHello` invoked, with the three stream replies, status 0 and closed delivered. */
async function streamed(): Promise<string> {
  await bootRpc();
  const tab = await startSession(P.sayHello, "grpc-invoke");
  await emitAll(tab, [
    { type: "open", handshake: grpcHandshake() },
    ...streamReplies(),
    grpcStatus(),
    closed(0),
  ]);
  return tab;
}

describe("AC-20 Services aside and method", () => {
  it("ac20_a_services_aside_lists_methods_with_kind_tags", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    const aside = await servicesAside();
    expect(
      byTestId("grpc-service", aside)
        .map(text)
        .some((t) => t.includes("helloworld.Greeter")),
    ).toBe(true);
    const tagged = (kind: string, name: string) =>
      `${tr("en", `grpc-kind-${kind}`)} ${name}`;
    const rows = byTestId("grpc-method-row", aside).map(text);
    for (const want of [
      tagged("unary", "SayHello"),
      tagged("server", "SayHelloStream"),
      tagged("bidi", "Chat"),
    ]) {
      expect(
        rows.some((r) => r.includes(want)),
        `${want} in ${rows.join(" | ")}`,
      ).toBe(true);
    }
    expect(methodRow("SayHelloStream").getAttribute("aria-current")).toBe(
      "true",
    );
  });

  it("ac20_a_choosing_a_method_row_edits_the_method_and_syncs_the_pop_up", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    await servicesAside();
    await fireEvent.click(methodRow("Chat"));
    await waitFor(() => expect(editsOf("Grpc").length).toBeGreaterThan(0));
    expect(editsOf("Grpc").at(-1).method).toBe(CHAT_METHOD);
    await waitFor(() => {
      const select = selectIn(one("grpc-method")!);
      const picked = select.selectedOptions[0];
      expect(`${picked?.value} ${text(picked ?? null)}`).toContain("Chat");
    });
    await waitFor(() =>
      expect(methodRow("Chat").getAttribute("aria-current")).toBe("true"),
    );
  });

  it("ac20_b_load_services_calls_grpc_services_then_refetch_refreshes", async () => {
    await bootRpc();
    await openRequest(P.fresh, true);
    const load = await find("grpc-services-load");
    expect(callCount("grpc_services")).toBe(0);
    await fireEvent.click(load);
    await waitFor(() => expect(callCount("grpc_services")).toBe(1));
    expect(lastCall("grpc_services")).toMatchObject({
      id: P.fresh,
      refresh: false,
    });
    await waitFor(() =>
      expect(byTestId("grpc-method-row").length).toBeGreaterThan(0),
    );
    await fireEvent.click(
      labelled(await find("grpc-services"), tr("en", "grpc-services-refetch")),
    );
    await waitFor(() => expect(callCount("grpc_services")).toBe(2));
    expect(lastCall("grpc_services")).toMatchObject({
      id: P.fresh,
      refresh: true,
    });
  });
});

describe("AC-20 source", () => {
  it("ac20_c_source_switch_edits_the_source_and_adds_proto_files", async () => {
    dialog.open.mockResolvedValue("/ws/protos/a.proto");
    await bootRpc();
    await openRequest(P.sayHello, true);
    const source = await find("grpc-source");
    expect(isOn(labelled(source, tr("en", "grpc-source-reflection")))).toBe(
      true,
    );
    await fireEvent.click(labelled(source, tr("en", "grpc-source-proto")));
    await waitFor(() =>
      expect(editsOf("Grpc").at(-1)?.source?.type).toBe("proto"),
    );

    await fireEvent.click(await find("grpc-proto-add"));
    await waitFor(() => expect(callCount("workspace_relative_path")).toBe(1));
    expect(lastCall("workspace_relative_path").path).toBe("/ws/protos/a.proto");
    await waitFor(() =>
      expect(editsOf("Grpc").at(-1)?.source?.files).toContain("protos/a.proto"),
    );
    await waitFor(() =>
      expect(byTestId("grpc-proto-file").map(text).join(" ")).toContain(
        "protos/a.proto",
      ),
    );

    await fireEvent.click(
      labelled(await find("grpc-source"), tr("en", "grpc-source-reflection")),
    );
    await waitFor(() =>
      expect(editsOf("Grpc").at(-1)?.source?.type).toBe("reflection"),
    );
  });
});

describe("AC-20 message tabs", () => {
  it("ac20_d_message_metadata_and_auth_tabs_with_the_metadata_count", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    const editor = await find("grpc-editor");
    expect(text(await find("grpc-tab-message"))).toContain(
      tr("en", "grpc-tab-message"),
    );
    const metadata = await find("grpc-tab-metadata");
    expect(text(metadata)).toContain(tr("en", "grpc-tab-metadata"));
    expect(text(metadata)).toMatch(/2/);
    expect(text(await find("grpc-tab-auth"))).toContain(
      tr("en", "grpc-tab-auth"),
    );
    expect((await cmTexts(editor)).some((t) => t.includes('"Sendrook"'))).toBe(
      true,
    );
    await fireEvent.click(metadata);
    await waitFor(() => expect(text(editor)).toContain("X-Tenant"));
  });

  it("ac20_d_footer_names_the_input_and_fill_with_example_replaces_the_message", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    await servicesAside();
    await waitFor(() =>
      expect(text(one("grpc-message-type"))).toBe(
        tr("en", "grpc-message-type", { type: "HelloRequest" }),
      ),
    );
    await fireEvent.click(await find("grpc-fill-example"));
    await waitFor(() => expect(callCount("grpc_skeleton")).toBe(1));
    expect(lastCall("grpc_skeleton")).toMatchObject({
      id: P.sayHello,
      method: STREAM_METHOD,
    });
    await waitFor(async () =>
      expect(await cmTexts(one("grpc-editor")!)).toContain(SKELETON),
    );
  });
});

describe("AC-20 invoke and results", () => {
  it("ac20_e_invoke_listens_before_session_open", async () => {
    await bootRpc();
    const tab = await startSession(P.sayHello, "grpc-invoke");
    expect(lastCall("session_open")).toMatchObject({ id: P.sayHello });
    const listened = order.indexOf(`listen:session://${tab}`);
    expect(listened, order.join(", ")).toBeGreaterThanOrEqual(0);
    expect(listened).toBeLessThan(order.indexOf("session_open"));
  });

  it("ac20_e_mod_enter_invokes_and_mod_period_closes", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    await find("grpc-editor");
    press("Enter", { mod: true }, document.body);
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    expect(arg(lastCall("session_open"), "id")).toBe(P.sayHello);
    const tab = arg(lastCall("session_open"), "tab_id");
    await emitAll(tab, [{ type: "open", handshake: grpcHandshake() }]);
    press(".", { mod: true, code: "Period" }, document.body);
    await waitFor(() => expect(callCount("session_close")).toBe(1));
    expect(arg(lastCall("session_close"), "tab_id")).toBe(tab);
  });

  it("ac20_f_messages_tab_counts_rows_with_plus_ms_and_the_status_reads_ok", async () => {
    await streamed();
    await waitFor(() => expect(text(one("grpc-tab-messages"))).toContain("3"));
    expect(text(one("grpc-tab-messages"))).toContain(
      tr("en", "grpc-tab-messages"),
    );
    const log = await find("message-log");
    expect(log.dataset.variant).toBe("grpc");
    const rows = byTestId("message-log-row", log).filter((r) =>
      text(r).includes("Hello Sendrook ("),
    );
    expect(rows).toHaveLength(3);
    for (const [i, r] of rows.entries())
      expect(text(r)).toContain(`{"message":"Hello Sendrook (${i + 1})"}`);
    // 400.4 ms between replies, rounded to whole ms.
    expect(text(rows[1]).split(/\s+/)).toContain("400");
    expect(text(rows[2]).split(/\s+/)).toContain("400");
    expect(text(log)).toContain(tr("en", "grpc-log-end", { code: 0 }));
    expect(text(one("grpc-status"))).toContain(
      tr("en", "grpc-status", { name: "OK", code: 0 }),
    );
    expect(one("grpc-tab-timeline")).not.toBeNull();
  });

  it("ac20_f_trailers_tab_shows_status_trailers_and_pretty_details", async () => {
    await bootRpc();
    const tab = await startSession(P.sayHello, "grpc-invoke");
    await emitAll(tab, [
      { type: "open", handshake: grpcHandshake() },
      grpcStatus(
        3,
        "INVALID_ARGUMENT",
        "name must not be fail",
        '{"code":3,"message":"name must not be fail"}',
      ),
      closed(3),
    ]);
    await fireEvent.click(await find("grpc-tab-trailers"));
    const trailers = await find("grpc-trailers");
    expect(text(trailers)).toContain("x-served-by");
    expect(text(trailers)).toContain("fixture");
    expect(text(trailers)).toContain('"code": 3');
  });

  it("ac20_h_error_status_shows_the_name_code_and_server_message_verbatim", async () => {
    await bootRpc();
    const tab = await startSession(P.sayHello, "grpc-invoke");
    await emitAll(tab, [
      { type: "open", handshake: grpcHandshake() },
      grpcStatus(3, "INVALID_ARGUMENT", "name must not be fail"),
      closed(3),
    ]);
    await waitFor(() =>
      expect(text(one("grpc-status"))).toContain(
        tr("en", "grpc-status", { name: "INVALID_ARGUMENT", code: 3 }),
      ),
    );
    expect(text(one("grpc-editor"))).toContain("name must not be fail");
  });
});

describe("AC-20 composer", () => {
  it("ac20_g_server_stream_has_no_composer", async () => {
    await bootRpc();
    await openRequest(P.sayHello, true);
    await servicesAside();
    const tab = await startSession(P.sayHello, "grpc-invoke");
    await emitAll(tab, [{ type: "open", handshake: grpcHandshake() }]);
    await settle(60);
    expect(one("grpc-composer")).toBeNull();
    expect(one("grpc-end-stream")).toBeNull();
  });

  it("ac20_g_bidi_chat_has_a_composer_that_sends_json_and_ends_the_stream", async () => {
    await bootRpc();
    await openRequest(P.chat, true);
    await servicesAside();
    const tab = await startSession(P.chat, "grpc-invoke");
    await emitAll(tab, [{ type: "open", handshake: grpcHandshake() }]);
    const composer = await find("grpc-composer");
    const body = '{"name":"x"}';
    const field = composer.querySelector<HTMLElement>("textarea, input");
    if (field) {
      field.focus();
      await fireEvent.input(field, { target: { value: body } });
    } else {
      const { EditorView } = await import("@codemirror/view");
      const view = EditorView.findFromDOM(
        composer.querySelector<HTMLElement>(".cm-editor")!,
      )!;
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: body },
        userEvent: "input.type",
      });
    }
    await fireEvent.click(await find("grpc-send"));
    await waitFor(() => expect(callCount("session_send")).toBe(1));
    const sent = callsOf("session_send")[0];
    expect(arg(sent, "tab_id")).toBe(tab);
    expect(sent.message).toEqual({ format: "json", text: body });

    await fireEvent.click(await find("grpc-end-stream"));
    await waitFor(() => expect(callCount("session_end")).toBe(1));
    expect(arg(lastCall("session_end"), "tab_id")).toBe(tab);
  });
});
