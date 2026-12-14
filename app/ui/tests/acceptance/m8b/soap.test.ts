// The SOAP editor of `CurrencyConverter` (Fixture GUI `soap`): the request line (kind pop-up, URL, Send),
// the operations aside (WSDL field, Load / Refetch, Service › Port › Operation tree, search), picking an
// operation (sample envelope, endpoint and SOAPAction, the replace confirmation), the request tabs with
// the auto SOAPAction header, the WSDL error line, and the response: a Fault card or the formatted XML.
//
// | Clause      | Tests |
// | AC-23.a–i   | ac23_a_* … ac23_i_* |
// | AC-23.k     | ac23_k_* |
// | AC-23.j     | not here: the look of the SOAP editor is [manual] |

import { cleanup, fireEvent, screen, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import {
  byTestId,
  errorInfo,
  press,
  responseView,
  sendActive,
  emitEvent,
} from "../harness";
import {
  arg,
  callCount,
  find,
  lastCall,
  one,
  openRequest,
  setText,
  settle,
  text,
  tr,
  valueOf,
} from "../m7a/helpers";
import {
  ACTION,
  ADDRESS,
  M,
  SAMPLE_ENVELOPE,
  USD_ENVELOPE,
  WSDL_URL,
  bootMqttSoap,
  confirmDialog,
  currencyWithTree,
  editsOf,
  expanded,
  freshCurrencyRequest,
  mqttSoapRequests,
  openCurrency,
  operationRows,
  order,
  sensorsRequest,
  shownLabel,
  toggleDisclosure,
  xmlBody,
  type Json,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const FAULT_BODY =
  '<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><soap:Fault><faultcode>soap:Client</faultcode><faultstring>Unknown currency XXX</faultstring><detail><code>E42</code></detail></soap:Fault></soap:Body></soap:Envelope>';

const RESULT_BODY =
  '<?xml version="1.0" encoding="utf-8"?><soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/"><soap:Body><ConvertCurrencyResponse xmlns="http://example.test/currency"><ConvertCurrencyResult>9.2</ConvertCurrencyResult></ConvertCurrencyResponse></soap:Body></soap:Envelope>';

function xmlView(
  status: number,
  reason: string,
  body: string,
  patch: Json = {},
): Json {
  return responseView({
    status,
    reason,
    bodyText: body,
    url: "http://127.0.0.1:7300/currency.asmx",
    headers: [["Content-Type", "text/xml; charset=utf-8"]],
    size: { headers: 80, wire: body.length, body: body.length },
    body: { len: body.length, mime: "text/xml", is_text: true, wire_len: null },
    ...patch,
  });
}

/** Opens `CurrencyConverter`, sends it with Mod+Enter and completes with `view`. */
async function respond(view: Json): Promise<void> {
  await openCurrency();
  const tab = await sendActive();
  emitEvent(`response://${tab}`, "Started");
  emitEvent(`response://${tab}`, { Completed: view });
  await screen.findByTestId("status-badge", {}, { timeout: 3000 });
}

const SEND_ARGS = { promptAnswers: {}, remember: false };

describe("AC-23 SOAP editor", () => {
  it("ac23_a_currency_converter_opens_the_soap_editor_with_its_request_line", async () => {
    await bootMqttSoap();
    await openCurrency();
    expect(one("realtime-editor")).toBeNull();
    expect(shownLabel(await find("soap-kind"))).toBe("SOAP");
    expect(valueOf(await find("soap-url"))).toBe(
      "http://{{soapHost}}/currency.asmx",
    );
  });

  it("ac23_b_send_button_sends_the_request", async () => {
    await bootMqttSoap();
    await openCurrency();
    await fireEvent.click(await find("soap-send"));
    await waitFor(() => expect(callCount("request_send")).toBe(1));
    const call = lastCall("request_send");
    expect(arg(call, "id")).toBe(M.currency);
    expect(typeof arg(call, "tab_id")).toBe("string");
    expect(call).toMatchObject(SEND_ARGS);
  });

  it("ac23_b_mod_enter_sends_the_request", async () => {
    await bootMqttSoap();
    await openCurrency();
    press("Enter", { mod: true });
    await waitFor(() => expect(callCount("request_send")).toBe(1));
    const call = lastCall("request_send");
    expect(arg(call, "id")).toBe(M.currency);
    expect(call).toMatchObject(SEND_ARGS);
  });

  it("ac23_c_wsdl_field_shows_the_spec_and_load_edits_then_lists_with_the_draft", async () => {
    await bootMqttSoap();
    await openCurrency();
    const wsdl = await find("soap-wsdl");
    expect(valueOf(wsdl)).toBe(WSDL_URL);
    await setText(wsdl, "wsdl/currency.wsdl");
    const before = callCount("soap_operations");
    order.length = 0;
    await fireEvent.click(await find("soap-wsdl-load"));
    await waitFor(() => expect(callCount("soap_operations")).toBe(before + 1));
    expect(editsOf("Soap").at(-1)?.wsdl).toBe("wsdl/currency.wsdl");
    const call = lastCall("soap_operations");
    expect(call.id).toBe(M.currency);
    expect(call.refresh).toBe(false);
    expect(call.draft?.id).toBe(M.currency);
    expect(call.draft?.soap?.wsdl).toBe("wsdl/currency.wsdl");
    const edit = order.indexOf("request_edit");
    const list = order.lastIndexOf("soap_operations");
    expect(edit, order.join(", ")).toBeGreaterThanOrEqual(0);
    expect(edit, order.join(", ")).toBeLessThan(list);
  });

  it("ac23_c_refetch_lists_with_refresh_true", async () => {
    await bootMqttSoap();
    await currencyWithTree();
    const before = callCount("soap_operations");
    await fireEvent.click(await find("soap-refetch"));
    await waitFor(() => expect(callCount("soap_operations")).toBe(before + 1));
    expect(lastCall("soap_operations").refresh).toBe(true);
  });

  it("ac23_d_tree_shows_service_ports_with_version_chips_and_the_chosen_operation", async () => {
    await bootMqttSoap();
    await currencyWithTree();
    const aside = await find("soap-operations");
    expect(text(await find("soap-service", aside))).toContain(
      "CurrencyConverter",
    );
    const ports = byTestId("soap-port", aside);
    expect(ports).toHaveLength(2);
    const chips = byTestId("soap-port-version", aside).map(text);
    expect(chips).toEqual([
      tr("en", "soap-version-11"),
      tr("en", "soap-version-12"),
    ]);
    const current = byTestId("soap-operation", aside).filter(
      (el) => el.getAttribute("aria-current") === "true",
    );
    expect(current).toHaveLength(1);
    expect(text(current[0])).toContain("ConvertCurrency");
    expect(current[0]).toBe(operationRows("ConvertCurrency")[0]);
  });

  it("ac23_d_search_list_keeps_only_list_currencies", async () => {
    await bootMqttSoap();
    await currencyWithTree();
    await setText(await find("soap-search"), "list");
    await waitFor(() => {
      const names = byTestId("soap-operation").map(text);
      expect(names.length).toBeGreaterThan(0);
      for (const n of names) expect(n).toContain("ListCurrencies");
    });
    expect(operationRows("ConvertCurrency")).toHaveLength(0);
  });

  it("ac23_e_picking_an_operation_on_an_unedited_envelope_fills_the_request_without_asking", async () => {
    await bootMqttSoap(
      {},
      mqttSoapRequests(sensorsRequest(), freshCurrencyRequest()),
    );
    await currencyWithTree();
    const before = callCount("request_edit");
    await fireEvent.click(operationRows("ConvertCurrency")[0]);
    await waitFor(() => expect(callCount("soap_envelope")).toBe(1));
    const call = lastCall("soap_envelope");
    expect(call).toMatchObject({
      id: M.currency,
      service: "CurrencyConverter",
      port: "CurrencyConverterSoap",
      operation: "ConvertCurrency",
    });
    expect(call.draft?.id).toBe(M.currency);
    await waitFor(() =>
      expect(editsOf("Body").at(-1)).toEqual(xmlBody(SAMPLE_ENVELOPE)),
    );
    expect(editsOf("Soap").at(-1)).toMatchObject({
      service: "CurrencyConverter",
      port: "CurrencyConverterSoap",
      operation: "ConvertCurrency",
      version: "soap11",
      action: ACTION,
    });
    expect(editsOf("Url").at(-1)).toBe(ADDRESS);
    expect(callCount("request_edit")).toBeGreaterThan(before);
    expect(
      document.querySelector('[role="alertdialog"]'),
      "no confirmation",
    ).toBeNull();
  });

  it("ac23_f_picking_an_operation_on_an_edited_envelope_asks_and_cancel_keeps_it", async () => {
    await bootMqttSoap();
    await currencyWithTree();
    const edits = callCount("request_edit");
    await fireEvent.click(operationRows("ListCurrencies")[0]);
    const dialog = await confirmDialog(tr("en", "soap-envelope-replace-title"));
    const cancel = Array.from(dialog.querySelectorAll("button")).find(
      (b) => text(b) !== tr("en", "soap-envelope-replace-confirm"),
    );
    expect(cancel, "a cancel button").toBeDefined();
    await fireEvent.click(cancel!);
    await settle(50);
    expect(callCount("request_edit")).toBe(edits);
    expect(callCount("soap_envelope")).toBe(0);
  });

  it("ac23_f_confirming_replaces_the_envelope_like_an_unedited_pick", async () => {
    await bootMqttSoap();
    await currencyWithTree();
    await fireEvent.click(operationRows("ListCurrencies")[0]);
    const dialog = await confirmDialog(tr("en", "soap-envelope-replace-title"));
    const ok = Array.from(dialog.querySelectorAll("button")).find(
      (b) => text(b) === tr("en", "soap-envelope-replace-confirm"),
    );
    expect(ok, "a Replace button").toBeDefined();
    await fireEvent.click(ok!);
    await waitFor(() => expect(callCount("soap_envelope")).toBe(1));
    expect(lastCall("soap_envelope")).toMatchObject({
      id: M.currency,
      service: "CurrencyConverter",
      port: "CurrencyConverterSoap",
      operation: "ListCurrencies",
    });
    await waitFor(() =>
      expect(editsOf("Body").at(-1)).toEqual(xmlBody(SAMPLE_ENVELOPE)),
    );
    expect(editsOf("Soap").at(-1)).toMatchObject({
      service: "CurrencyConverter",
      port: "CurrencyConverterSoap",
      operation: "ListCurrencies",
      action: "",
    });
  });

  it("ac23_g_request_tabs_envelope_headers_auth_scripts_settings", async () => {
    await bootMqttSoap();
    const editor = await openCurrency();
    for (const id of [
      "soap-tab-envelope",
      "soap-tab-headers",
      "soap-tab-auth",
      "soap-tab-scripts",
      "soap-tab-settings",
    ])
      await find(id, editor);
    await fireEvent.click(await find("soap-tab-envelope", editor));
    const envelope = await find("soap-envelope", editor);
    await waitFor(() =>
      expect(envelope.querySelector(".cm-editor")).not.toBeNull(),
    );
    expect(valueOf(envelope)).toBe(USD_ENVELOPE);

    await fireEvent.click(await find("soap-tab-headers", editor));
    await waitFor(() =>
      expect(callCount("request_auto_headers")).toBeGreaterThan(0),
    );
    // The automatic headers fold under one row of the headers table, as in the HTTP editor.
    await fireEvent.click(await find("auto-headers-toggle", editor));
    await waitFor(() => {
      const rows = byTestId("auto-header-row").map(text).join(" | ");
      expect(rows).toContain("SOAPAction");
      expect(rows).toContain(ACTION);
    });
  });

  it("ac23_h_fault_warning_shows_the_fault_card_above_the_body", async () => {
    await bootMqttSoap({ responseBody: FAULT_BODY });
    await respond(
      xmlView(500, "Internal Server Error", FAULT_BODY, {
        warnings: [
          {
            code: "soap.fault",
            args: {
              code: "soap:Client",
              reason: "Unknown currency XXX",
              detail: "<code>E42</code>",
            },
            message: "SOAP Fault soap:Client: Unknown currency XXX",
          },
        ],
      }),
    );
    const card = await find("soap-fault");
    expect(text(await find("soap-fault-code", card))).toContain("soap:Client");
    expect(text(await find("soap-fault-reason", card))).toContain(
      "Unknown currency XXX",
    );
    const body = await find("response-body");
    expect(
      card.compareDocumentPosition(body) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    const detail = await find("soap-fault-detail", card);
    expect(expanded(detail)).toBe(false);
    await toggleDisclosure(detail);
    await waitFor(() => expect(expanded(one("soap-fault-detail")!)).toBe(true));
    expect(text(card)).toContain("<code>E42</code>");
  });

  it("ac23_i_wsdl_fetch_failed_shows_the_fluent_text_in_soap_error", async () => {
    const detail = {
      location: "http://127.0.0.1:7300/missing.wsdl",
      status: "404",
    };
    await bootMqttSoap({
      handlers: {
        soap_operations: () => {
          throw errorInfo("soap.wsdl_fetch_failed", detail);
        },
      },
    });
    await openCurrency();
    await fireEvent.click(await find("soap-wsdl-load"));
    const err = await find("soap-error");
    await waitFor(() =>
      expect(text(err)).toContain(tr("en", "soap-wsdl_fetch_failed", detail)),
    );
  });

  it("ac23_k_result_envelope_shows_formatted_xml_without_a_fault_card", async () => {
    await bootMqttSoap({ responseBody: RESULT_BODY });
    await respond(xmlView(200, "OK", RESULT_BODY));
    const view = (await find("resp-view")) as HTMLElement;
    const select =
      view instanceof HTMLSelectElement ? view : view.querySelector("select")!;
    expect(select.value).toBe("pretty");
    expect(text(await find("resp-format"))).toBe("XML");
    await waitFor(() => expect(text(one("response-body"))).toContain("9.2"));
    expect(one("soap-fault")).toBeNull();
  });
});
