// The Sync Collection sheet (AC-30): the preview of the open spec against its first linked collection
// (else a new one) and again on a target change; the five sections with their default choices, a kept
// edit's Keep Mine / Use Spec with both previews; Apply commits the chosen keys with the vars revision
// shown, closes the sheet and leaves the done message whose Undo is one `spec_sync_undo`; an empty plan
// says up to date, or offers Apply when it only links; errors stay in the sheet by code; warnings by code.

import {
  cleanup,
  fireEvent,
  render,
  waitFor,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  SpecEntry_Serialize,
  SpecLink,
  SyncPlan_Serialize,
  SyncReport_Serialize,
} from "../../bindings";
import { setLang, t } from "../../i18n";
import { current, specs } from "../../stores/apidesign";
import { notify } from "../../stores/notify";
import StatusMessage from "../../ui/StatusMessage.svelte";
import { calls, mockCommands } from "../../../test/ipc-mock";
import SpecSyncSheet from "./SpecSyncSheet.svelte";

const PETS = "specs/pets.yaml";
const PETS_API: SpecLink = {
  collection: "c-pets",
  name: "Pets API",
  stale: true,
};
const OTHER: SpecLink = {
  collection: "c-other",
  name: "Pets copy",
  stale: false,
};

function entry(collections: SpecLink[]): SpecEntry_Serialize {
  return {
    path: PETS,
    name: "pets.yaml",
    version: "3.1.0",
    errors: 0,
    warnings: 0,
    revision: "r1",
    collections,
  };
}

function emptyPlan(
  patch: Partial<SyncPlan_Serialize> = {},
): SyncPlan_Serialize {
  return {
    id: "plan-1",
    spec: PETS,
    spec_revision: "r1",
    collection: "c-pets",
    collection_name: "Pets API",
    added: [],
    updated: [],
    conflicts: [],
    moved: [],
    orphaned: [],
    unchanged: 3,
    relink: false,
    warnings: [],
    ...patch,
  };
}

/** The plan of scenario S, plus one moved request so every section has a row. */
const planS = (): SyncPlan_Serialize =>
  emptyPlan({
    added: [
      {
        key: "add:DELETE /pets/{id}",
        operation: "DELETE /pets/{id}",
        name: "Delete pet",
        folder: "Pet ops",
      },
    ],
    updated: [
      {
        key: "upd:r-list",
        request: "r-list",
        name: "All pets",
        groups: ["params"],
      },
      {
        key: "upd:collection",
        request: null,
        name: "Pets API",
        groups: ["base_url"],
      },
    ],
    conflicts: [
      {
        key: "con:r-list:name",
        request: "r-list",
        name: "All pets",
        group: "name",
        ours: "All pets",
        theirs: "List all pets",
      },
      {
        key: "con:r-get:headers",
        request: "r-get",
        name: "Get pet",
        group: "headers",
        ours: "X-Trace: 1",
        theirs: "X-Api-Version: 2",
      },
    ],
    moved: [
      {
        key: "mov:r-old",
        request: "r-old",
        name: "Old",
        from: "/old",
        to: "/new",
      },
    ],
    orphaned: [
      {
        key: "del:r-create",
        request: "r-create",
        name: "Create pet",
        operation: "POST /pets",
      },
    ],
    unchanged: 0,
  });

const report = (): SyncReport_Serialize => ({
  collection: "c-pets",
  created: ["r-del"],
  updated: ["r-list", "r-get"],
  deleted: [],
  undo: 42,
  delete_undo: null,
  tree: { name: "ws", nodes: [] } as never,
  warnings: [],
});

type Handler = (args: any) => unknown;

/** Opens the sheet on `PETS` linked to `links`, the engine previewing `plan(args)`; `extra` adds or replaces commands. */
async function openSheet(
  links: SpecLink[],
  plan: (args: any) => SyncPlan_Serialize,
  extra: Record<string, Handler> = {},
) {
  let listed = 0;
  mockCommands({
    spec_sync_preview: plan,
    spec_sync_commit: () => report(),
    spec_sync_undo: () => ({ tree: { name: "ws", nodes: [] }, warnings: [] }),
    spec_list: () => {
      listed += 1;
      return [entry(links.map((l) => ({ ...l, stale: false })))];
    },
    env_list: () => ({ revision: 7 }),
    ...extra,
  } as never);
  specs.set([entry(links)]);
  current.set({ path: PETS, text: "openapi: 3.1.0\n", revision: "r1" });
  const onclose = vi.fn();
  render(StatusMessage);
  render(SpecSyncSheet, { props: { onclose } });
  await waitFor(() => expect(byTestId("spec-sync-sheet")).not.toBeNull());
  await waitFor(() => expect(calls("spec_sync_preview").length).toBe(1));
  return { onclose, listed: () => listed };
}

const byTestId = (id: string) =>
  document.querySelector<HTMLElement>(`[data-testid="${id}"]`);
const rows = (section: string) =>
  Array.from(
    byTestId(section)?.querySelectorAll<HTMLElement>(
      '[data-testid="spec-sync-row"]',
    ) ?? [],
  );
const rowOf = (key: string) =>
  document.querySelector<HTMLElement>(
    `[data-testid="spec-sync-row"][data-key="${CSS.escape(key)}"]`,
  );
const checkOf = (key: string) =>
  rowOf(key)?.querySelector<HTMLInputElement>('input[type="checkbox"]') ?? null;
const choiceOf = (key: string) =>
  within(rowOf(key)!).getByTestId("spec-sync-conflict-choice");
const pressed = (group: HTMLElement) =>
  group.querySelector('[aria-pressed="true"]')?.textContent?.trim();

beforeEach(() => {
  setLang("en");
  notify.clear();
});

afterEach(() => {
  cleanup();
  specs.set([]);
  current.set(null);
});

describe("ac30 sync collection sheet", () => {
  it("ac30_a_preview_uses_the_first_linked_collection_or_null", async () => {
    await openSheet([PETS_API, OTHER], () => planS());
    expect(calls("spec_sync_preview")).toEqual([
      { path: PETS, collection: "c-pets" },
    ]);
    cleanup();

    await openSheet([], () => emptyPlan({ collection: null }));
    expect(calls("spec_sync_preview")).toEqual([
      { path: PETS, collection: null },
    ]);
  });

  it("ac30_b_target_lists_linked_collections_and_new_and_a_change_previews_again", async () => {
    await openSheet([PETS_API, OTHER], () => planS());
    const select = byTestId("spec-sync-target") as HTMLSelectElement;
    const labels = Array.from(select.options).map((o) => o.textContent?.trim());
    expect(labels).toEqual([
      "Pets API",
      "Pets copy",
      t("apidesign-sync-target-new"),
    ]);

    await fireEvent.change(select, { target: { value: "c-other" } });
    await waitFor(() => expect(calls("spec_sync_preview").length).toBe(2));
    expect(calls("spec_sync_preview")[1]).toEqual({
      path: PETS,
      collection: "c-other",
    });

    await fireEvent.change(select, {
      target: { value: select.options[2].value },
    });
    await waitFor(() => expect(calls("spec_sync_preview").length).toBe(3));
    expect(calls("spec_sync_preview")[2]).toEqual({
      path: PETS,
      collection: null,
    });
  });

  it("ac30_c_five_sections_added_updated_moved_checked_orphaned_not", async () => {
    await openSheet([PETS_API], () => planS());
    await waitFor(() => expect(rowOf("add:DELETE /pets/{id}")).not.toBeNull());
    expect(rows("spec-sync-added").map((r) => r.dataset.key)).toEqual([
      "add:DELETE /pets/{id}",
    ]);
    expect(rows("spec-sync-updated").map((r) => r.dataset.key)).toEqual([
      "upd:r-list",
      "upd:collection",
    ]);
    expect(rows("spec-sync-conflicts").map((r) => r.dataset.key)).toEqual([
      "con:r-list:name",
      "con:r-get:headers",
    ]);
    expect(rows("spec-sync-moved").map((r) => r.dataset.key)).toEqual([
      "mov:r-old",
    ]);
    expect(rows("spec-sync-orphaned").map((r) => r.dataset.key)).toEqual([
      "del:r-create",
    ]);
    for (const key of [
      "add:DELETE /pets/{id}",
      "upd:r-list",
      "upd:collection",
      "mov:r-old",
    ])
      expect(checkOf(key)?.checked).toBe(true);
    expect(checkOf("del:r-create")?.checked).toBe(false);
  });

  it("ac30_d_e_conflicts_default_keep_mine_and_apply_commits_the_chosen_keys", async () => {
    await openSheet([PETS_API], () => planS());
    await waitFor(() => expect(rowOf("con:r-list:name")).not.toBeNull());
    for (const key of ["con:r-list:name", "con:r-get:headers"])
      expect(pressed(choiceOf(key))).toBe(t("apidesign-sync-keep-mine"));
    const row = rowOf("con:r-get:headers")!;
    expect(within(row).getByTestId("spec-sync-ours").textContent?.trim()).toBe(
      "X-Trace: 1",
    );
    expect(
      within(row).getByTestId("spec-sync-theirs").textContent?.trim(),
    ).toBe("X-Api-Version: 2");

    await fireEvent.click(
      within(choiceOf("con:r-get:headers")).getByText(
        t("apidesign-sync-use-spec"),
      ),
    );
    expect(pressed(choiceOf("con:r-get:headers"))).toBe(
      t("apidesign-sync-use-spec"),
    );
    await fireEvent.click(checkOf("del:r-create")!);
    await fireEvent.click(checkOf("mov:r-old")!);

    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(calls("spec_sync_commit").length).toBe(1));
    const sent = calls("spec_sync_commit")[0] as {
      id: string;
      include: string[];
      theirs: string[];
      expectedVarsRevision: number;
    };
    expect(sent.id).toBe("plan-1");
    expect([...sent.include].sort()).toEqual([
      "add:DELETE /pets/{id}",
      "del:r-create",
      "upd:collection",
      "upd:r-list",
    ]);
    expect(sent.theirs).toEqual(["con:r-get:headers"]);
    expect(sent.expectedVarsRevision).toBe(7);
  });

  it("ac30_f_k_done_closes_the_sheet_and_undo_is_one_spec_sync_undo_each_refreshing_the_list", async () => {
    const { onclose, listed } = await openSheet([PETS_API], () => planS());
    await waitFor(() => expect(byTestId("spec-sync-apply")).not.toBeNull());
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(onclose).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(listed()).toBe(1));
    let stale: boolean | undefined;
    specs.subscribe((s) => (stale = s[0]?.collections[0]?.stale))();
    expect(stale).toBe(false);
    expect(byTestId("status-message")?.textContent).toContain(
      t("apidesign-sync-done", { created: 1, updated: 2, deleted: 0 }),
    );

    await fireEvent.click(byTestId("status-message-undo")!);
    await waitFor(() =>
      expect(calls("spec_sync_undo")).toEqual([{ undo: 42 }]),
    );
    await waitFor(() => expect(listed()).toBe(2));
  });

  it("ac30_g_empty_plan_says_up_to_date_or_applies_only_the_link", async () => {
    await openSheet([PETS_API], () => emptyPlan());
    await waitFor(() => expect(byTestId("spec-sync-nothing")).not.toBeNull());
    expect(byTestId("spec-sync-apply")).toBeNull();
    cleanup();

    await openSheet([PETS_API], () => emptyPlan({ relink: true }));
    await waitFor(() => expect(byTestId("spec-sync-relink")).not.toBeNull());
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() =>
      expect(calls("spec_sync_commit")).toEqual([
        { id: "plan-1", include: [], theirs: [], expectedVarsRevision: 7 },
      ]),
    );
  });

  it("ac30_h_commit_errors_stay_in_the_sheet_and_a_stale_revision_reloads_env", async () => {
    let fail = { code: "spec.sync_expired", message: "expired" };
    const { onclose } = await openSheet([PETS_API], () => planS(), {
      spec_sync_commit: () => {
        throw fail;
      },
    });
    await waitFor(() => expect(byTestId("spec-sync-apply")).not.toBeNull());
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() =>
      expect(byTestId("spec-sync-error")?.dataset.code).toBe(
        "spec.sync_expired",
      ),
    );
    expect(byTestId("spec-sync-error")?.textContent?.trim()).toBe(
      t("spec-sync_expired"),
    );

    fail = { code: "vars.stale_revision", message: "stale" };
    const envLoads = calls("env_list").length;
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() =>
      expect(byTestId("spec-sync-error")?.dataset.code).toBe(
        "vars.stale_revision",
      ),
    );
    await waitFor(() => expect(calls("env_list").length).toBe(envLoads + 1));
    expect(onclose).not.toHaveBeenCalled();
    expect(byTestId("spec-sync-sheet")).not.toBeNull();
  });

  it("ac30_h_a_second_sync_and_a_sync_after_undo_send_the_vars_revision_after_the_last_write", async () => {
    // Each commit and each undo writes the vars file, so the engine's revision moves on.
    let revision = 7;
    await openSheet([PETS_API], () => planS(), {
      env_list: () => ({ revision }),
      spec_sync_commit: () => {
        revision += 1;
        return report();
      },
      spec_sync_undo: () => {
        revision += 1;
        return { tree: { name: "ws", nodes: [] }, warnings: [] };
      },
    });
    const sent = () =>
      calls("spec_sync_commit").map(
        (c) => (c as { expectedVarsRevision: number }).expectedVarsRevision,
      );
    await waitFor(() => expect(byTestId("spec-sync-apply")).not.toBeNull());
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(sent()).toEqual([7]));
    await waitFor(() => expect(byTestId("spec-sync-apply")?.hasAttribute("disabled")).toBe(false));

    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(sent()).toEqual([7, 8]));
    await waitFor(() => expect(byTestId("status-message-undo")).not.toBeNull());

    await fireEvent.click(byTestId("status-message-undo")!);
    await waitFor(() => expect(calls("spec_sync_undo").length).toBe(1));
    await waitFor(() => expect(calls("env_list").length).toBeGreaterThanOrEqual(3));
    await waitFor(() => expect(byTestId("spec-sync-apply")?.hasAttribute("disabled")).toBe(false));
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(sent()).toEqual([7, 8, 10]));
  });

  it("ac20_b_undo_warnings_show_in_the_status_message", async () => {
    const warnings = [
      { code: "spec.sync_undo_stale", args: { name: "All pets" }, message: "kept" },
    ];
    await openSheet([PETS_API], () => planS(), {
      spec_sync_undo: () => ({ tree: { name: "ws", nodes: [] }, warnings }),
    });
    await waitFor(() => expect(byTestId("spec-sync-apply")).not.toBeNull());
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(byTestId("status-message-undo")).not.toBeNull());
    await fireEvent.click(byTestId("status-message-undo")!);
    await waitFor(() =>
      expect(byTestId("status-message")?.textContent).toContain(
        t("apidesign-sync-undone"),
      ),
    );
    expect(byTestId("status-message-warnings")?.textContent?.trim()).toBe(
      t("notify-warnings", { count: 1 }),
    );
  });

  it("ac30_h_a_request_changed_since_the_preview_says_so_and_previews_again", async () => {
    const { onclose } = await openSheet([PETS_API], () => planS(), {
      spec_sync_commit: () => {
        throw { code: "spec.sync_stale", message: "stale" };
      },
    });
    await waitFor(() => expect(byTestId("spec-sync-apply")).not.toBeNull());
    await fireEvent.click(byTestId("spec-sync-apply")!);
    await waitFor(() => expect(calls("spec_sync_preview").length).toBe(2));
    await waitFor(() =>
      expect(byTestId("spec-sync-error")?.dataset.code).toBe("spec.sync_stale"),
    );
    expect(byTestId("spec-sync-error")?.textContent?.trim()).toBe(
      t("spec-sync_stale"),
    );
    expect(rows("spec-sync-added").length).toBe(1);
    expect(onclose).not.toHaveBeenCalled();
  });

  it("ac30_i_a_warning_row_per_plan_warning_by_code", async () => {
    const warnings = [
      {
        code: "spec.sync_duplicate_link",
        args: { operation: "GET /pets/{id}" },
        message: "dup",
      },
      { code: "import.openapi_unsupported", args: {}, message: "x" },
    ];
    await openSheet([PETS_API], () => ({ ...planS(), warnings }) as never);
    await waitFor(() =>
      expect(
        document.querySelectorAll('[data-testid="spec-sync-warning"]').length,
      ).toBe(2),
    );
    const codes = Array.from(
      document.querySelectorAll<HTMLElement>(
        '[data-testid="spec-sync-warning"]',
      ),
    ).map((w) => w.dataset.code);
    expect(codes).toEqual([
      "spec.sync_duplicate_link",
      "import.openapi_unsupported",
    ]);
  });
});
