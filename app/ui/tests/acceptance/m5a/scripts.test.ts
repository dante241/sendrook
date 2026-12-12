// Scripts of a request (tab `Scripts`) and of a collection or folder (fourth section of the
// item settings dialog): kind pop-up, caption, JavaScript editor with `pm.` completions,
// saving through the existing commands, no script evaluation in the UI.
//
// | Clause  | Tests |
// | AC-19.a | ac19_a_scripts_tab_between_body_and_settings |
// | AC-19.b | ac19_b_dot_only_when_a_block_is_filled |
// | AC-19.c | ac19_c_kind_defaults_to_first_filled_block, ac19_c_kind_defaults_to_pre_request_without_scripts |
// | AC-19.d | ac19_d_caption_line_numbers_and_js_highlight |
// | AC-19.e | ac19_e_pm_completions_list_the_api |
// | AC-19.f | ac19_f_typing_dirties_and_save_carries_scripts |
// | AC-19.g | ac19_g_ui_never_evaluates_or_parses_scripts |
// | AC-20.a | ac20_a_scripts_is_the_fourth_section |
// | AC-20.b | ac20_b_section_shows_collection_scripts_and_switches_kind |
// | AC-20.c | ac20_c_save_sends_item_scripts_set, ac20_c_cancel_writes_nothing |
// | AC-20.d | ac20_d_stale_revision_keeps_the_dialog_open |

import { fireEvent, waitFor } from "@testing-library/svelte";
import { currentCompletions, startCompletion } from "@codemirror/autocomplete";
import { describe, expect, it } from "vitest";
import {
  arg,
  callCount,
  calls,
  errorInfo,
  one,
  openRequest,
  press,
  request,
  tabs,
  tr,
  type Json,
} from "../harness";
import { configure, sections } from "../m3b/helpers";
import {
  bootShop,
  calledTimes,
  choose,
  click,
  errorCard,
  find,
  selectOf,
  shopRequests,
  text,
  uiSources,
} from "../m4r/helpers";
import { ID, editorIn, on, typeAtEnd } from "./helpers";

const POST = [
  "const res = pm.response.json();",
  'pm.test("echoes name", () => pm.expect(res.json.name).to.eql("Sendrook"));',
  'pm.test("status 200", () => pm.response.to.have.status(200));',
].join("\n");
const COLLECTION_PRE =
  'pm.collectionVariables.set("calls", String(Number(pm.collectionVariables.get("calls")) + 1));';
const COLLECTION_POST =
  'pm.test("collection ok", () => pm.expect(pm.response.code).to.be.below(500));';
const PM = [
  "environment",
  "variables",
  "collectionVariables",
  "globals",
  "request",
  "response",
  "test",
  "expect",
  "sendRequest",
  "info",
];

/** Shop requests where `List users` has a post-response script only. */
function withScripts(): Record<string, Json> {
  const requests = shopRequests();
  requests[ID.list] = {
    ...requests[ID.list],
    scripts: { pre_request: "", post_response: POST },
  };
  return requests;
}

async function scriptsOf(
  id: string,
  requests: Record<string, Json> = withScripts(),
): Promise<HTMLElement> {
  await bootShop({ requests });
  await openRequest(id, true);
  await click("req-tab-scripts");
  return find("scripts-panel");
}

/** Selects the kind option labelled `label` on the `scripts-kind` pop-up. */
async function pickKind(panel: HTMLElement, label: string): Promise<void> {
  const kind = await find("scripts-kind", panel);
  const option = Array.from(selectOf(kind).options).find(
    (o) => text(o) === label,
  );
  expect(option, `kind option ${label}`).toBeDefined();
  await choose(kind, option!.value);
}

function kindLabel(panel: HTMLElement): string {
  const select = selectOf(one("scripts-kind", panel)!);
  return text(select.options[select.selectedIndex]);
}

async function doc(panel: HTMLElement): Promise<string> {
  return (
    await editorIn(await find("scripts-editor", panel))
  ).state.doc.toString();
}

describe("request scripts tab", () => {
  it("ac19_a_scripts_tab_between_body_and_settings", async () => {
    await bootShop({ requests: withScripts() });
    await openRequest(ID.list, true);
    const bar = await find("request-tabs");
    const ids = Array.from(bar.querySelectorAll('[data-testid^="req-tab-"]'))
      .map((e) => e.getAttribute("data-testid")!)
      .filter((id) => id !== "req-tab-count" && id !== "req-tab-dot");
    expect(ids).toEqual(
      [
        "params",
        "auth",
        "headers",
        "body",
        "scripts",
        "settings",
        "docs",
        "examples",
      ].map((k) => `req-tab-${k}`),
    );
    expect(text(one("req-tab-scripts", bar))).toContain(
      tr("en", "editor-tab-scripts"),
    );
  });

  it("ac19_b_dot_only_when_a_block_is_filled", async () => {
    await bootShop({ requests: withScripts() });
    await openRequest(ID.list, true);
    const tab = await find("req-tab-scripts");
    expect(one("req-tab-dot", tab)).not.toBeNull();

    await openRequest(ID.del, true);
    await waitFor(() =>
      expect(
        tabs().find((t) => t.getAttribute("aria-selected") === "true")
          ?.textContent,
      ).toContain("Delete user"),
    );
    await waitFor(() =>
      expect(one("req-tab-dot", one("req-tab-scripts")!)).toBeNull(),
    );
  });

  it("ac19_c_kind_defaults_to_first_filled_block", async () => {
    const panel = await scriptsOf(ID.list);
    await waitFor(() =>
      expect(kindLabel(panel)).toBe(tr("en", "scripts-kind-post")),
    );
    expect(await doc(panel)).toBe(POST);

    await pickKind(panel, tr("en", "scripts-kind-pre"));
    await waitFor(async () => expect(await doc(panel)).toBe(""));
    await pickKind(panel, tr("en", "scripts-kind-post"));
    await waitFor(async () => expect(await doc(panel)).toBe(POST));
  });

  it("ac19_c_kind_defaults_to_pre_request_without_scripts", async () => {
    const panel = await scriptsOf(ID.del);
    await waitFor(() =>
      expect(kindLabel(panel)).toBe(tr("en", "scripts-kind-pre")),
    );
    expect(await doc(panel)).toBe("");
  });

  it("ac19_d_caption_line_numbers_and_js_highlight", async () => {
    const panel = await scriptsOf(ID.list);
    const caption = await find("scripts-caption", panel);
    expect(text(caption)).toBe(tr("en", "scripts-caption"));
    expect(text(caption)).toBe("JavaScript · pm.*");
    const editor = await find("scripts-editor", panel);
    await waitFor(() =>
      expect(editor.querySelector(".cm-lineNumbers")).not.toBeNull(),
    );
    await waitFor(() =>
      expect(editor.querySelector(".cm-content span[class]")).not.toBeNull(),
    );
  });

  it("ac19_e_pm_completions_list_the_api", async () => {
    const panel = await scriptsOf(ID.list);
    const view = await editorIn(await find("scripts-editor", panel));
    typeAtEnd(view, "\npm.");
    startCompletion(view);
    await waitFor(() => {
      const labels = currentCompletions(view.state).map((c) =>
        c.label.replace(/^pm\./, ""),
      );
      for (const name of PM) expect(labels, name).toContain(name);
    });
  });

  it("ac19_f_typing_dirties_and_save_carries_scripts", async () => {
    const panel = await scriptsOf(ID.list);
    const view = await editorIn(await find("scripts-editor", panel));
    typeAtEnd(view, '\nconsole.log("saved-marker");');
    await waitFor(() =>
      expect(
        document
          .querySelector('[data-testid="tab"][data-active]')
          ?.hasAttribute("data-dirty"),
      ).toBe(true),
    );
    press("s", { mod: true, code: "KeyS" }, document.body);
    await waitFor(() => expect(callCount("request_save")).toBeGreaterThan(0));
    const written = JSON.stringify([
      ...(calls("request_edit" as never) as Json[]),
      ...(calls("request_save" as never) as Json[]),
    ]);
    expect(written).toContain("saved-marker");
  });

  it("ac19_g_ui_never_evaluates_or_parses_scripts", () => {
    const sources = [
      ...uiSources("src/lib/components/scripts", /\.(svelte|ts)$/),
      ...uiSources("src/lib/cm", /script\.ts$/),
    ].filter(([p]) => !p.endsWith(".test.ts"));
    expect(
      sources.length,
      "ScriptsPanel and lib/cm/script.ts exist",
    ).toBeGreaterThanOrEqual(2);
    for (const [path, src] of sources) {
      expect(src, path).not.toMatch(/\beval\s*\(/);
      expect(src, path).not.toMatch(/\bnew\s+Function\s*\(|\bFunction\s*\(/);
      expect(src, path).not.toMatch(
        /from\s+['"](acorn|esprima|@babel\/[^'"]+|quickjs[^'"]*|espree|meriyah)['"]/,
      );
    }
  });
});

// ---------------------------------------------------------------- item settings dialog

type ItemState = { revision: number; scripts: Json; stale: boolean };

function itemHandlers(s: ItemState): Record<string, (a: Json) => unknown> {
  const config = (id: string) => ({
    id,
    variables: [],
    headers: [],
    auth: { type: "inherit" },
    scripts: s.scripts,
    revision: s.revision,
  });
  return {
    item_config_get: (a: Json) => config(a.id),
    item_scripts_set: (a: Json) => {
      if (s.stale || arg(a, "expected_revision") !== s.revision)
        throw errorInfo("vars.stale_revision");
      s.scripts = a.scripts;
      s.revision += 1;
      return config(a.id);
    },
  };
}

async function scriptsSection(
  patch: Partial<ItemState> = {},
): Promise<{ dlg: HTMLElement; panel: HTMLElement; s: ItemState }> {
  const s: ItemState = {
    revision: 1,
    scripts: { pre_request: COLLECTION_PRE, post_response: COLLECTION_POST },
    stale: false,
    ...patch,
  };
  await bootShop({ handlers: itemHandlers(s) });
  const dlg = await configure(ID.users);
  await fireEvent.click(await find("item-config-section-scripts", dlg));
  return { dlg, panel: await find("scripts-panel", dlg), s };
}

describe("item settings scripts section", () => {
  it("ac20_a_scripts_is_the_fourth_section", async () => {
    await bootShop({
      handlers: itemHandlers({ revision: 1, scripts: {}, stale: false }),
    });
    const dlg = await configure(ID.users);
    const buttons = sections(dlg);
    expect(buttons).toHaveLength(4);
    expect(
      buttons[3].dataset.testid ??
        buttons[3].closest("[data-testid]")?.getAttribute("data-testid"),
    ).toBe("item-config-section-scripts");
    expect(text(buttons[3])).toBe(tr("en", "config-scripts"));
  });

  it("ac20_b_section_shows_collection_scripts_and_switches_kind", async () => {
    const { dlg, panel } = await scriptsSection();
    expect(on(one("item-config-section-scripts", dlg))).toBe(true);
    await waitFor(async () => expect(await doc(panel)).toBe(COLLECTION_PRE));
    await pickKind(panel, tr("en", "scripts-kind-post"));
    await waitFor(async () => expect(await doc(panel)).toBe(COLLECTION_POST));
  });

  it("ac20_c_save_sends_item_scripts_set", async () => {
    const { dlg, panel } = await scriptsSection();
    const view = await editorIn(await find("scripts-editor", panel));
    typeAtEnd(view, '\npm.variables.set("x", "1");');
    await click("item-config-save", dlg);
    await calledTimes("item_scripts_set", 1);
    const call = (calls("item_scripts_set" as never) as Json[])[0];
    expect(call.id).toBe(ID.users);
    expect(arg(call, "expected_revision")).toBe(1);
    expect(call.scripts.pre_request).toBe(
      `${COLLECTION_PRE}\npm.variables.set("x", "1");`,
    );
    expect(call.scripts.post_response).toBe(COLLECTION_POST);
  });

  it("ac20_c_cancel_writes_nothing", async () => {
    const { dlg, panel } = await scriptsSection();
    const view = await editorIn(await find("scripts-editor", panel));
    typeAtEnd(view, "\n// dropped");
    await click("item-config-cancel", dlg);
    await waitFor(() => expect(one("item-config-dialog")).toBeNull());
    expect(callCount("item_scripts_set")).toBe(0);
    expect(callCount("item_config_set")).toBe(0);
  });

  it("ac20_d_stale_revision_keeps_the_dialog_open", async () => {
    const { dlg, panel } = await scriptsSection({ stale: true });
    const view = await editorIn(await find("scripts-editor", panel));
    typeAtEnd(view, "\n// late");
    await click("item-config-save", dlg);
    await errorCard("vars.stale_revision");
    expect(one("item-config-dialog")).not.toBeNull();
  });
});
