// Workspace trust in the UI: the Alert a send answered with `workspace.trust_required` opens
// (title, body from the census, Trust / Don't Run Scripts / Review Scripts…), the resend after
// an answer, and the trust marks of the workspace switcher, Welcome and Workspace Settings.
//
// | Clause  | Tests |
// | AC-22.a | ac22_a_trust_required_opens_the_alert |
// | AC-22.b | ac22_b_body_names_git_and_counts, ac22_b_zero_counts_are_left_out |
// | AC-22.c | ac22_c_folder_origin_body_has_no_git |
// | AC-22.d | ac22_d_trust_then_resends_once, ac22_d_enter_is_trust |
// | AC-22.e | ac22_e_deny_resends_and_status_bar_warns, ac22_e_escape_is_deny |
// | AC-22.f | ac22_f_review_opens_collection_scripts_without_sending |
// | AC-22.g | ac22_g_no_alert_again_after_deny |
// | AC-23.a | ac23_a_switcher_marks_untrusted_recent |
// | AC-23.b | ac23_b_welcome_marks_untrusted_recent |
// | AC-23.c | ac23_c_settings_untrusted_badge_group_and_trust_button |
// | AC-23.d | ac23_d_settings_trusted_group_and_revoke (trust calls name the row's path) |
// | AC-23.e | ac23_e_welcome_follows_a_trust_change, ac23_e_settings_follow_revoke |

import { fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import {
  arg,
  boot,
  byTestId,
  callCount,
  emitEvent,
  errorInfo,
  ipcLog,
  lastCall,
  one,
  openRequest,
  press,
  sendActive,
  tr,
  type Json,
} from "../harness";
import { trCode } from "../m2/helpers";
import {
  calledTimes,
  click,
  dialogs,
  find,
  gone,
  lastArg,
  load,
  settle,
  statusMessage,
  text,
} from "../m4r/helpers";
import {
  BLOG,
  ID,
  PAYMENTS,
  bootTrust,
  census,
  on,
  testsView,
  trustAlert,
  trustHandlers,
  trustRequired,
  trustState,
  trustedRow,
  trustElsewhere,
  warning,
  type TrustState,
} from "./helpers";

afterEach(() => {
  window.history.replaceState(null, "", "/");
});

/** Boots the trust world, sends `List users` and waits for the Alert. */
async function asked(
  s: TrustState = trustState(),
): Promise<{ s: TrustState; alert: HTMLElement; tab: string }> {
  await bootTrust(s);
  await openRequest(ID.list, true);
  const tab = await sendActive();
  return { s, alert: await trustAlert(), tab };
}

/** `ipcLog` index of the last `cmd`. */
const lastIndex = (cmd: string) => ipcLog.lastIndexOf(cmd);

describe("trust alert", () => {
  it("ac22_a_trust_required_opens_the_alert", async () => {
    const { alert } = await asked();
    expect(
      alert.getAttribute("role") === "alertdialog" ||
        alert.closest('[role="alertdialog"]') !== null,
    ).toBe(true);
    expect(text(await find("trust-alert-title", alert))).toBe(
      'Do you trust the scripts in "payments-api"?',
    );
    expect(text(one("trust-alert-title", alert))).toBe(
      tr("en", "trust-title", { name: "payments-api" }),
    );
    for (const id of [
      "trust-alert-trust",
      "trust-alert-deny",
      "trust-alert-review",
    ])
      expect(one(id, alert), id).not.toBeNull();
    expect(callCount("request_send")).toBe(1);
  });

  it("ac22_b_body_names_git_and_counts", async () => {
    const { alert } = await asked();
    const body = text(await find("trust-alert-body", alert));
    expect(body).toContain(
      "This workspace came from Git and has 14 scripts (collection, 1 folder, 11 requests)",
    );
  });

  it("ac22_b_zero_counts_are_left_out", async () => {
    const { alert } = await asked(
      trustState({
        ask: trustRequired("git", census({ total: 12, folders: 0 })),
      }),
    );
    const body = text(await find("trust-alert-body", alert));
    expect(body).toContain("12 scripts (collection, 11 requests)");
    expect(body).not.toMatch(/folder/i);
  });

  it("ac22_c_folder_origin_body_has_no_git", async () => {
    const { alert } = await asked(trustState({ ask: trustRequired("folder") }));
    const body = text(await find("trust-alert-body", alert));
    expect(body).toContain("14 scripts");
    expect(body).not.toContain("Git");
  });

  it("ac22_d_trust_then_resends_once", async () => {
    const { alert } = await asked();
    await fireEvent.click(await find("trust-alert-trust", alert));
    await calledTimes("workspace_trust_set", 1);
    expect(lastArg("workspace_trust_set", "decision")).toBe("trust");
    await calledTimes("request_send", 2);
    expect(lastIndex("workspace_trust_set")).toBeLessThan(
      lastIndex("request_send"),
    );
    await gone("trust-alert");
  });

  it("ac22_d_enter_is_trust", async () => {
    const { alert } = await asked();
    press(
      "Enter",
      {},
      document.activeElement && alert.contains(document.activeElement)
        ? document.activeElement
        : alert,
    );
    await calledTimes("workspace_trust_set", 1);
    expect(lastArg("workspace_trust_set", "decision")).toBe("trust");
    await calledTimes("request_send", 2);
  });

  it("ac22_e_deny_resends_and_status_bar_warns", async () => {
    const { alert } = await asked();
    await fireEvent.click(await find("trust-alert-deny", alert));
    await calledTimes("workspace_trust_set", 1);
    expect(lastArg("workspace_trust_set", "decision")).toBe("deny");
    await calledTimes("request_send", 2);
    expect(lastIndex("workspace_trust_set")).toBeLessThan(
      lastIndex("request_send"),
    );
    const tab = arg(lastCall("request_send"), "tab_id");
    const skipped = warning("script.skipped_untrusted", { count: "5" });
    void emitEvent(`response://${tab}`, "Started");
    void emitEvent(`response://${tab}`, {
      Completed: testsView([], { warnings: [skipped] }),
    });
    await waitFor(async () =>
      expect(text(await statusMessage())).toContain(
        trCode("en", "script.skipped_untrusted", { count: 5 }),
      ),
    );
  });

  it("ac22_e_escape_is_deny", async () => {
    const { alert } = await asked();
    press(
      "Escape",
      {},
      document.activeElement && alert.contains(document.activeElement)
        ? document.activeElement
        : alert,
    );
    await calledTimes("workspace_trust_set", 1);
    expect(lastArg("workspace_trust_set", "decision")).toBe("deny");
    await calledTimes("request_send", 2);
  });

  it("ac22_f_review_opens_collection_scripts_without_sending", async () => {
    const { alert } = await asked();
    await fireEvent.click(await find("trust-alert-review", alert));
    const dlg = await find("item-config-dialog");
    await waitFor(() =>
      expect(lastArg("item_config_get", "id")).toBe(ID.users),
    );
    await waitFor(() =>
      expect(on(one("item-config-section-scripts", dlg))).toBe(true),
    );
    await find("scripts-panel", dlg);
    await settle();
    expect(callCount("request_send")).toBe(1);
    expect(callCount("workspace_trust_set")).toBe(0);
  });

  it("ac22_g_no_alert_again_after_deny", async () => {
    const { alert } = await asked();
    await fireEvent.click(await find("trust-alert-deny", alert));
    await calledTimes("request_send", 2);
    await gone("trust-alert");
    press("Enter", { mod: true });
    await calledTimes("request_send", 3);
    expect(one("trust-alert")).toBeNull();
    expect(
      dialogs().filter((d) =>
        d.querySelector('[data-testid="trust-alert-title"]'),
      ),
    ).toHaveLength(0);
  });
});

// ---------------------------------------------------------------- switcher and Welcome

const NOT_TRUSTED = () => tr("en", "workspace-not-trusted");

function labelOf(item: HTMLElement | undefined): HTMLElement | null {
  return item ? one("workspace-trust-label", item) : null;
}

describe("trust marks of recent workspaces", () => {
  it("ac23_a_switcher_marks_untrusted_recent", async () => {
    const s = trustState({ trusted: new Set([BLOG]), state: "trusted" });
    await bootTrust(s);
    await click("ws-button");
    const menu = await find("ws-menu");
    const item = (path: string) =>
      byTestId("ws-recent-item", menu).find((i) => i.dataset.path === path);
    await waitFor(() =>
      expect(text(labelOf(item(PAYMENTS)))).toBe(NOT_TRUSTED()),
    );
    expect(NOT_TRUSTED()).toContain("not trusted");
    expect(labelOf(item(BLOG))).toBeNull();
    const roots: string[] = arg(lastCall("workspace_trust_roots"), "roots");
    expect(roots).toEqual(expect.arrayContaining([PAYMENTS, BLOG]));
  });

  async function welcome(s: TrustState): Promise<HTMLElement> {
    const failingOpen = () => {
      throw errorInfo("workspace.not_found", { path: PAYMENTS });
    };
    await boot({
      settings: s.settings,
      handlers: { ...trustHandlers(s), workspace_open: failingOpen },
    });
    return find("welcome");
  }

  it("ac23_b_welcome_marks_untrusted_recent", async () => {
    const s = trustState({ trusted: new Set([BLOG]) });
    const page = await welcome(s);
    const item = (path: string) =>
      byTestId("welcome-recent-item", page).find(
        (i) => i.dataset.path === path,
      );
    await waitFor(() =>
      expect(text(labelOf(item(PAYMENTS)))).toBe(NOT_TRUSTED()),
    );
    expect(labelOf(item(BLOG))).toBeNull();
  });

  it("ac23_e_welcome_follows_a_trust_change", async () => {
    const s = trustState();
    const page = await welcome(s);
    const item = () =>
      byTestId("welcome-recent-item", page).find(
        (i) => i.dataset.path === PAYMENTS,
      );
    await waitFor(() => expect(labelOf(item())).not.toBeNull());
    trustElsewhere(s, PAYMENTS);
    await waitFor(() => expect(labelOf(item())).toBeNull());
    expect(one("welcome")).toBe(page);
  });
});

// ---------------------------------------------------------------- Workspace Settings

const SHOP = "/Users/dev/Projects/storefront-api";
const BILLING = "/Users/dev/Projects/billing";

function entries(): Json[] {
  return [
    { path: SHOP, name: "Storefront API", missing: false, open: true },
    { path: BILLING, name: "Billing", missing: false, open: false },
  ];
}

function info(path: string): Json {
  const e = entries().find((x) => x.path === path)!;
  return {
    path,
    name: e.name,
    format_version: 5,
    request_count: 12,
    environments: [],
    default_env: null,
    settings: { timeout_ms: 30000, follow_redirects: true, verify_tls: true },
    open: e.open,
  };
}

/** The Workspaces window on `path`, SHOP trusted, BILLING not. */
async function settingsWindow(path: string): Promise<TrustState> {
  const s = trustState({ state: "trusted", trusted: new Set([SHOP]) });
  s.settings = {
    ...s.settings,
    recent_workspaces: [SHOP, BILLING],
    trusted_workspaces: [trustedRow(SHOP)],
  };
  const { default: WorkspacesWindow } = await load<{ default: Json }>(
    "WorkspacesWindow.svelte",
  );
  window.history.replaceState(
    null,
    "",
    `/?view=workspaces&path=${encodeURIComponent(path)}`,
  );
  await boot(
    {
      label: "workspaces",
      windowKey: "workspaces",
      settings: s.settings,
      handlers: {
        ...trustHandlers(s, path),
        workspaces_list: () => entries(),
        workspaces_info: (a: Json) => info(a.path),
      },
    },
    { app: WorkspacesWindow },
  );
  await find("workspaces-window");
  await waitFor(() => expect(byTestId("wss-row")).toHaveLength(2));
  return s;
}

const rowOf = (path: string) =>
  byTestId("wss-row").find((r) => r.dataset.path === path)!;

describe("workspace settings trust", () => {
  it("ac23_c_settings_untrusted_badge_group_and_trust_button", async () => {
    await settingsWindow(BILLING);
    await waitFor(() =>
      expect(text(one("workspace-trust-badge", rowOf(BILLING)))).toBe(
        tr("en", "workspaces-untrusted-badge"),
      ),
    );
    expect(tr("en", "workspaces-untrusted-badge")).toBe("Untrusted");
    expect(one("workspace-trust-badge", rowOf(SHOP))).toBeNull();
    const group = await find("workspace-trust-group");
    expect(text(group)).toContain(tr("en", "trust-state-untrusted"));
    expect(text(group)).toContain(tr("en", "trust-explain"));
    const action = await find("workspace-trust-action", group);
    expect(text(action)).toBe(tr("en", "trust-open"));
    await fireEvent.click(action);
    await trustAlert();
    // The workspaces window has no workspace of its own: it names the row's.
    expect(lastArg("workspace_trust_get", "path")).toBe(BILLING);
  });

  it("ac23_d_settings_trusted_group_and_revoke", async () => {
    await settingsWindow(SHOP);
    const group = await find("workspace-trust-group");
    await waitFor(() =>
      expect(text(group)).toContain(tr("en", "trust-state-trusted")),
    );
    const action = await find("workspace-trust-action", group);
    expect(text(action)).toBe(tr("en", "trust-revoke"));
    await fireEvent.click(action);
    await calledTimes("workspace_trust_set", 1);
    expect(lastArg("workspace_trust_set", "decision")).toBe("revoke");
    expect(lastArg("workspace_trust_set", "path")).toBe(SHOP);
  });

  it("ac23_e_settings_follow_revoke", async () => {
    await settingsWindow(SHOP);
    const group = await find("workspace-trust-group");
    await waitFor(() =>
      expect(text(one("workspace-trust-action", group))).toBe(
        tr("en", "trust-revoke"),
      ),
    );
    await fireEvent.click(one("workspace-trust-action", group)!);
    await calledTimes("workspace_trust_set", 1);
    await waitFor(() =>
      expect(text(one("workspace-trust-group"))).toContain(
        tr("en", "trust-state-untrusted"),
      ),
    );
    await waitFor(() =>
      expect(one("workspace-trust-badge", rowOf(SHOP))).not.toBeNull(),
    );
    expect(text(one("workspace-trust-action"))).toBe(tr("en", "trust-open"));
  });
});
