// T24 (AC-14.b with AC-02.d/e, AC-07.g): warnings only the commit knows — `ImportReport.warnings` such as
// an environment renamed, a global kept or a plaintext credential — reach the user once the Import dialog
// has closed, each translated by its code. Driven through the app: palette `import-open`, paste, preview,
// commit.
import { fireEvent, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import {
  bootWorkspace,
  calls,
  defaultRequests,
  envSnapshot,
  one,
  treeOf,
  type Json,
} from "../../../../tests/acceptance/harness";
import { availability, executeCommand } from "../../commands";
import { setLang, tCode } from "../../i18n";
import { notify } from '../../stores/notify';

/** A pasted batch of one Postman environment. */
const PREVIEW = {
  id: "01HXIMPRPT0000000000000P01",
  inputs: 1,
  sources: [
    {
      path: "",
      name: "Pasted text",
      files: 0,
      format: "postman_environment",
      error: null,
      items: [{ key: "i-env", kind: "environment", name: "dev", rename: null, folders: 0, requests: 0, variables: 1, included_default: true }],
      examples: 0,
      scripts: 0,
      secrets: 0,
      warnings: [],
    },
  ],
  secret_names: [],
  warnings: [],
};

const REPORT_WARNINGS: {
  code: string;
  args: Record<string, string>;
  message: string;
}[] = [
  {
    code: "import.env_renamed",
    args: { from: "Dev", to: "Dev (2)" },
    message: "renamed",
  },
  { code: "import.global_exists", args: { key: "baseUrl" }, message: "kept" },
  {
    code: "secret.plaintext",
    args: { kind: "bearer", field: "Authorization" },
    message: "plaintext",
  },
];

const translated = REPORT_WARNINGS.map((w) => tCode(w.code, w.args));

async function importWith(warnings: Json[]) {
  await bootWorkspace({
    envSnapshot: envSnapshot({ revision: 2 }),
    handlers: {
      import_preview_text: () => PREVIEW,
      import_commit: () => ({
        created: [],
        environments: ["01HXIMPRPE0000000000000E01"],
        tree: treeOf(defaultRequests()),
        warnings,
      }),
    },
  });
  await waitFor(() => expect(availability("import-open").enabled).toBe(true), {
    timeout: 3000,
  });
  await executeCommand("import-open");
  const dialog = await waitFor(() => {
    const el = one("import-dialog");
    if (!el) throw new Error("import-dialog is not open");
    return el;
  });
  await fireEvent.input(one("import-text", dialog)!, {
    target: { value: '{"_postman_variable_scope":"environment"}' },
  });
  await fireEvent.click(one("import-preview-text", dialog)!);
  const commit = await waitFor(() => {
    const el = one("import-commit", dialog) as HTMLButtonElement;
    expect(el.disabled).toBe(false);
    return el;
  });
  await fireEvent.click(commit);
  await waitFor(() => expect(calls("import_commit")).toHaveLength(1));
  // The sheet stays on its Done step until closed.
  const close = await waitFor(() => {
    const el = one("import-close", dialog);
    if (!el) throw new Error("no import-close");
    return el;
  });
  await fireEvent.click(close);
  await waitFor(() => expect(one("import-dialog")).toBeNull());
}

afterEach(() => {
  notify.clear();
  setLang("en");
});

describe("t24 commit-time warnings", () => {
  it("t24_each_report_warning_is_shown_translated_after_the_dialog_closes", async () => {
    for (const [i, text] of translated.entries())
      expect(text, REPORT_WARNINGS[i].code).not.toBe(REPORT_WARNINGS[i].code);
    await importWith(REPORT_WARNINGS);
    const button = await waitFor(() => {
      const el = document.querySelector<HTMLElement>('[data-testid="status-message-warnings"]');
      if (!el) throw new Error("no status-message-warnings");
      return el;
    });
    await fireEvent.click(button);
    for (const text of translated) {
      await waitFor(() => expect(document.body.textContent).toContain(text));
    }
  });

  it("t24_no_report_warning_text_when_the_report_has_none", async () => {
    await importWith([]);
    await new Promise((r) => setTimeout(r, 50));
    const body = document.body.textContent ?? "";
    for (const text of translated) expect(body).not.toContain(text);
  });
});
