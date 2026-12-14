// The GraphQL editor of `Countries` with operation `subscription OnPrice` (Fixture GUI
// `graphql-subscribe`): Run / Subscribe / Stop on `graphql-run`, `session://<tab>` before
// `session_open`, the MessageLog result pane, the editor footer, the Subscription group of the Settings
// tab and the coded close error.
//
// | Clause      | Tests |
// | AC-21.a–g   | ac21_* |

import { cleanup, fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { errorInfo, press } from "../harness";
import {
  callCount,
  chooseLabel,
  closedEvent,
  emitAll,
  find,
  lastCall,
  logRowEls,
  one,
  openRequest,
  optionTexts,
  selectIn,
  setText,
  settle,
  text,
  tr,
} from "../m7a/helpers";
import {
  P,
  bootDialects,
  dialectRequests,
  editsOf,
  inputIn,
  nextPreview,
  nextRows,
  openEvent,
  order,
  subscribe,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const runLabel = () => text(one("graphql-run"));

async function editor(): Promise<HTMLElement> {
  await openRequest(P.countries, true);
  return find("graphql-editor");
}

/** Opens the section tab of `editor` whose label starts with `label`. */
async function section(root: HTMLElement, label: string): Promise<void> {
  const tab = Array.from(
    root.querySelectorAll<HTMLElement>('[role="tab"]'),
  ).find((t) => text(t).startsWith(label));
  if (!tab) throw new Error(`no section tab ${label}`);
  await fireEvent.click(tab);
  await settle();
}

/** Subscribed and `open` received; returns the tab. */
async function live(rows: Json[] = []): Promise<string> {
  const tab = await subscribe();
  await emitAll(tab, [openEvent(), ...rows]);
  await waitFor(() => expect(runLabel()).toBe(tr("en", "graphql-stop")));
  return tab;
}

async function commitText(el: HTMLElement, value: string): Promise<void> {
  await setText(el, value);
  const field = el.matches("input, textarea")
    ? el
    : el.querySelector<HTMLElement>("input, textarea");
  if (field && !field.closest(".cm-editor")) await fireEvent.blur(field);
  else {
    const cm = el.querySelector<HTMLElement>(".cm-content");
    if (cm) await fireEvent.blur(cm);
  }
}

describe("AC-21 GraphqlEditor subscriptions", () => {
  it("ac21_a_subscription_operation_shows_subscribe_and_a_query_shows_run", async () => {
    await bootDialects();
    await editor();
    await waitFor(() => expect(runLabel()).toBe(tr("en", "graphql-subscribe")));

    cleanup();
    await bootDialects({}, dialectRequests("Countries"));
    await editor();
    await waitFor(() => expect(runLabel()).toBe(tr("en", "graphql-run")));
    await chooseLabel(await find("graphql-operation"), "subscription OnPrice");
    await waitFor(() => expect(runLabel()).toBe(tr("en", "graphql-subscribe")));
  });

  it("ac21_a_query_countries_runs_through_request_send", async () => {
    await bootDialects({}, dialectRequests("Countries"));
    await editor();
    await fireEvent.click(await find("graphql-run"));
    await waitFor(() => expect(callCount("request_send")).toBe(1));
    expect(callCount("session_open")).toBe(0);
  });

  it("ac21_b_subscribe_listens_before_session_open_and_never_sends", async () => {
    await bootDialects();
    const tab = await subscribe();
    expect(lastCall("session_open")).toEqual({
      tabId: tab,
      id: P.countries,
      promptAnswers: {},
      remember: false,
    });
    const listened = order.indexOf(`listen:session://${tab}`);
    expect(listened, order.join(", ")).toBeGreaterThanOrEqual(0);
    expect(listened).toBeLessThan(order.indexOf("session_open"));
    expect(callCount("request_send")).toBe(0);
  });

  it("ac21_b_mod_enter_subscribes", async () => {
    await bootDialects();
    const root = await editor();
    await waitFor(() => expect(runLabel()).toBe(tr("en", "graphql-subscribe")));
    const target = root.querySelector<HTMLElement>(".cm-content") ?? root;
    target.focus();
    press("Enter", { mod: true }, target);
    await waitFor(() => expect(callCount("session_open")).toBe(1));
    expect(callCount("request_send")).toBe(0);
  });

  it("ac21_c_open_turns_the_button_into_stop_which_closes", async () => {
    await bootDialects();
    const tab = await live();
    await fireEvent.click(await find("graphql-run"));
    await waitFor(() => expect(callCount("session_close")).toBe(1));
    expect(lastCall("session_close")).toEqual({ tabId: tab });
    await emitAll(tab, [closedEvent(1000, null, { kind: "client" })]);
    await waitFor(() => expect(runLabel()).toBe(tr("en", "graphql-subscribe")));
  });

  it("ac21_c_mod_period_stops", async () => {
    await bootDialects();
    const tab = await live();
    press(".", { mod: true }, one("graphql-editor")!);
    await waitFor(() => expect(callCount("session_close")).toBe(1));
    expect(lastCall("session_close")).toEqual({ tabId: tab });
  });

  it("ac21_d_result_pane_is_the_message_log_and_a_row_opens_pretty_json", async () => {
    await bootDialects({
      handlers: {
        session_message: (a: Json) => ({
          format: "text",
          data: nextPreview(Number(a.seq)),
          size: nextPreview(Number(a.seq)).length,
          truncated: false,
        }),
      },
    });
    await live(nextRows());
    const pane = await find("graphql-subscription");
    await waitFor(() => expect(logRowEls()).toHaveLength(3));
    expect(pane.querySelector('[data-testid="message-log"]')).not.toBeNull();
    expect(
      logRowEls().every((r) => pane.contains(r)),
      "rows sit in graphql-subscription",
    ).toBe(true);
    expect(text(logRowEls()[0])).toContain(nextPreview(1));
    expect(one("response-viewer")).toBeNull();

    await fireEvent.click(logRowEls()[0]);
    const detail = await find("message-detail");
    await waitFor(() => expect(text(detail)).toContain('"value": 101'));
  });

  it("ac21_e_footer_says_subscriptions_run_over_websocket", async () => {
    await bootDialects();
    await editor();
    const hint = await find("graphql-subscription-hint");
    expect(text(hint)).toContain(
      "Subscriptions run over WebSocket (graphql-ws)",
    );
    expect(text(hint)).toContain(tr("en", "graphql-subscription-hint"));
  });

  it("ac21_f_settings_group_edits_url_protocol_and_init_payload", async () => {
    await bootDialects();
    const root = await editor();
    await section(root, "Settings");
    const group = await find("graphql-ws-group");
    const url = await find("graphql-ws-url", group);
    expect(inputIn(url).getAttribute("placeholder")).toBe(
      tr("en", "graphql-ws-url-placeholder"),
    );
    await commitText(url, "ws://127.0.0.1:4000/custom");
    await waitFor(() =>
      expect(editsOf("GraphqlWs").at(-1)?.url).toBe(
        "ws://127.0.0.1:4000/custom",
      ),
    );

    const protocol = await find("graphql-ws-protocol", group);
    expect(optionTexts(protocol)).toEqual([
      tr("en", "graphql-ws-protocol-auto"),
      tr("en", "graphql-ws-protocol-transport-ws"),
      tr("en", "graphql-ws-protocol-legacy"),
    ]);
    expect(optionTexts(protocol)).toEqual([
      "Auto",
      "graphql-transport-ws",
      "graphql-ws (legacy)",
    ]);
    const hint = tr("en", "graphql-ws-protocol-hint");
    expect([
      protocol.getAttribute("title"),
      selectIn(protocol).title,
    ]).toContain(hint);
    await chooseLabel(protocol, tr("en", "graphql-ws-protocol-legacy"));
    await waitFor(() =>
      expect(editsOf("GraphqlWs").at(-1)?.protocol).toBe("legacy"),
    );

    const init = '{"token": "{{apiKey}}"}';
    await commitText(await find("graphql-ws-init", group), init);
    await waitFor(() =>
      expect(editsOf("GraphqlWs").at(-1)?.init_payload).toBe(init),
    );
  });

  it("ac21_f_all_empty_with_auto_removes_the_block", async () => {
    const requests = dialectRequests();
    requests[P.countries] = {
      ...requests[P.countries],
      graphql_ws: { url: "ws://127.0.0.1:4000/custom" },
    };
    await bootDialects({}, requests);
    const root = await editor();
    await section(root, "Settings");
    const url = await find("graphql-ws-url", await find("graphql-ws-group"));
    await commitText(url, "");
    await waitFor(() => expect(editsOf("GraphqlWs").at(-1)).toBeNull());
  });

  it("ac21_g_rejected_close_shows_the_fluent_text_of_the_code", async () => {
    await bootDialects();
    const tab = await live();
    const detail = { code: "4403", reason: "Forbidden" };
    await emitAll(tab, [
      closedEvent(4403, "Forbidden", {
        kind: "error",
        error: errorInfo("graphql.subscription_rejected", detail),
      }),
    ]);
    const pane = await find("graphql-subscription");
    await waitFor(() =>
      expect(text(pane)).toContain(
        tr("en", "graphql-subscription_rejected", detail),
      ),
    );
  });
});
