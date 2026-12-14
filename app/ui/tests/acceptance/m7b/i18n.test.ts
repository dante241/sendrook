// i18n, a11y and style guards of the gRPC / MCP strings: every Fluent key of the contract in en and vi
// (with en / vi parity of the new files), every new code translated, the editors in vi, the GRPC / MCP
// badge tooltips and icon-button labels, the contrast test and the hard-coded-style guard.
//
// | Clause  | Tests |
// | AC-22.a | ac22_a_* (`cargo test -p sendrook-i18n` runs in the gate) |
// | AC-22.b | ac22_b_* |
// | AC-22.c | ac22_c_* |
// | AC-22.d | ac22_d_* |
// | AC-22.e | not here: the method kind tag pair (`--badge-fg` on `--badge-bg` over `--bg-2`) is in `contrast.test.ts` `protocol panes`, which runs in the gate |
// | AC-22.f | ac22_f_* (the guard's own run is `pnpm -C app/ui test`) |

import { cleanup, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { row, tr, userSettings } from "../harness";
import { exists, mustRead, repoFiles } from "../m4r/helpers";
import {
  P,
  bootRpc,
  find,
  openRequest,
  readyLocalTools,
  servicesAside,
  settle,
  text,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const KEYS: Record<string, string[]> = {
  protocols: ["request-kind-grpc", "request-kind-mcp"],
  sidebar: [
    "sidebar-request-new-name-grpc",
    "sidebar-request-new-name-mcp",
    "new-menu-request-grpc",
    "new-menu-request-mcp",
    "ctx-request-kind-grpc",
    "ctx-request-kind-mcp",
  ],
  palette: ["palette-cmd-new-request-grpc", "palette-cmd-new-request-mcp"],
  grpc: [
    "grpc-invoke",
    "grpc-source-reflection",
    "grpc-source-proto",
    "grpc-services",
    "grpc-services-load",
    "grpc-services-refetch",
    "grpc-proto-add",
    "grpc-tab-message",
    "grpc-tab-metadata",
    "grpc-tab-auth",
    "grpc-message-type",
    "grpc-fill-example",
    "grpc-send",
    "grpc-end-stream",
    "grpc-tab-messages",
    "grpc-tab-trailers",
    "grpc-tab-timeline",
    "grpc-status",
    "grpc-kind-unary",
    "grpc-kind-server",
    "grpc-kind-client",
    "grpc-kind-bidi",
    "grpc-log-end",
  ],
  mcp: [
    "mcp-transport-stdio",
    "mcp-transport-http",
    "mcp-connect",
    "mcp-restart",
    "mcp-disconnect",
    "mcp-status-connected",
    "mcp-status-connecting",
    "mcp-status-closed",
    "mcp-cap-tools",
    "mcp-cap-resources",
    "mcp-cap-prompts",
    "mcp-filter-tools",
    "mcp-call-tool",
    "mcp-read-resource",
    "mcp-get-prompt",
    "mcp-field-type",
    "mcp-field-required",
    "mcp-field-default",
    "mcp-result",
    "mcp-log",
    "mcp-log-count",
    "mcp-confirm-title",
    "mcp-confirm-body",
    "mcp-confirm-run",
    "mcp-env",
    "mcp-cwd",
  ],
  trust: ["trust-part-commands", "trust-hint-commands"],
};

const ERRORS = [
  "grpc.h2_required",
  "grpc.reflection_unavailable",
  "grpc.proto_not_found",
  "grpc.proto_invalid",
  "grpc.method_not_found",
  "grpc.message_invalid",
  "grpc.metadata_invalid",
  "grpc.message_too_large",
  "grpc.compression_unsupported",
  "mcp.spawn_failed",
  "mcp.server_exited",
  "mcp.http_status",
  "mcp.rpc_error",
  "mcp.arguments_invalid",
  "mcp.timeout",
  "mcp.version_unsupported",
  "mcp.call_missing",
  "http.cancelled",
  "session.receive_only",
  "session.not_open",
  "workspace.trust_required",
  "workspace.path_outside",
  "send.kind_unsupported",
  "export.kind_unsupported",
];
const WARNINGS = [
  "grpc.header_reserved",
  "grpc.auth_unsupported",
  "mcp.input_required",
  "mcp.list_truncated",
  "import.grpc_proto_not_imported",
  "run.kind_skipped",
  "export.kind_skipped",
];

/** Message ids (top-level `key =` lines) of a Fluent file. */
function keys(ftl: string): string[] {
  return ftl
    .split("\n")
    .map((l) => /^([a-z][a-z0-9_-]*)\s*=/.exec(l)?.[1])
    .filter((k): k is string => Boolean(k));
}

const vi = () => userSettings({ onboarding_seen: true, language: "vi" });

describe("AC-22 Fluent keys and codes", () => {
  it("ac22_a_every_contract_key_is_in_en_and_vi", () => {
    for (const [file, wanted] of Object.entries(KEYS)) {
      for (const lang of ["en", "vi"]) {
        const have = keys(mustRead(`locales/${lang}/${file}.ftl`));
        for (const k of wanted)
          expect(have, `${lang}/${file}.ftl lacks ${k}`).toContain(k);
      }
    }
    for (const file of ["grpc", "mcp"]) {
      expect(
        [...keys(mustRead(`locales/vi/${file}.ftl`))].sort(),
        `${file}.ftl en / vi parity`,
      ).toEqual([...keys(mustRead(`locales/en/${file}.ftl`))].sort());
    }
  });

  it("ac22_a_counts_take_the_plural_form", () => {
    expect(tr("en", "mcp-log-count", { count: 1 })).toBe("1 message");
    expect(tr("en", "mcp-log-count", { count: 5 })).toBe("5 messages");
    expect(tr("en", "trust-part-commands", { count: 1 })).toBe(
      "1 local command",
    );
    expect(tr("en", "trust-part-commands", { count: 2 })).toBe(
      "2 local commands",
    );
  });

  it("ac22_b_every_new_code_has_an_errors_ftl_key_in_en_and_vi", () => {
    for (const lang of ["en", "vi"]) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of [...ERRORS, ...WARNINGS])
        expect(
          have.has(code.replaceAll(".", "-")),
          `${lang} errors.ftl lacks ${code}`,
        ).toBe(true);
    }
  });
});

describe("AC-22 editors in vi", () => {
  /** `key`'s vi text is on screen, and its en text (when different) is not. */
  function translated(root: HTMLElement, ids: string[]) {
    const all = text(root);
    for (const id of ids) {
      const v = tr("vi", id);
      const e = tr("en", id);
      expect(all, `vi ${id}`).toContain(v);
      if (e !== v) expect(all.split(v).join(""), `en ${id}`).not.toContain(e);
    }
  }

  it("ac22_c_grpc_editor_in_vi_has_no_english_app_strings", async () => {
    await bootRpc({ settings: vi() });
    await openRequest(P.sayHello, true);
    await servicesAside();
    const editor = await find("grpc-editor");
    await waitFor(() =>
      translated(editor, [
        "grpc-invoke",
        "grpc-tab-message",
        "grpc-tab-metadata",
        "grpc-tab-auth",
        "grpc-fill-example",
        "grpc-services",
      ]),
    );
    expect(text(editor)).toContain("Tin nhắn");
    expect(text(editor)).toContain("Siêu dữ liệu");
    // Server names stay as they are.
    expect(text(editor)).toContain("helloworld.Greeter");
    expect(text(editor)).toContain("SayHelloStream");
  });

  it("ac22_c_mcp_editor_in_vi_has_no_english_app_strings", async () => {
    await bootRpc({ settings: vi() });
    await readyLocalTools();
    const editor = await find("mcp-editor");
    await waitFor(() =>
      translated(editor, [
        "mcp-transport-http",
        "mcp-restart",
        "mcp-cap-tools",
        "mcp-cap-resources",
        "mcp-cap-prompts",
      ]),
    );
    expect(text(editor)).toContain("search_files");
  });
});

describe("AC-22 a11y", () => {
  it("ac22_d_grpc_and_mcp_badges_carry_the_kind_tooltip", async () => {
    await bootRpc();
    expect(
      (await row(P.sayHello)).querySelector(".m-other")!.getAttribute("title"),
    ).toBe(tr("en", "request-kind-grpc"));
    expect(
      (await row(P.localTools))
        .querySelector(".m-other")!
        .getAttribute("title"),
    ).toBe(tr("en", "request-kind-mcp"));
  });

  it("ac22_d_icon_only_buttons_of_the_editors_have_an_aria_label", async () => {
    const unlabelled = (editor: HTMLElement) =>
      Array.from(
        editor.querySelectorAll<HTMLElement>('button, [role="button"]'),
      )
        .filter(
          (b) =>
            text(b) === "" &&
            !(b.getAttribute("aria-label") ?? "").trim() &&
            !(b.getAttribute("aria-labelledby") ?? "").trim(),
        )
        .map((b) => b.outerHTML.slice(0, 120));
    await bootRpc();
    await openRequest(P.sayHello, true);
    await servicesAside();
    expect(unlabelled(await find("grpc-editor"))).toEqual([]);
    await readyLocalTools();
    expect(unlabelled(await find("mcp-editor"))).toEqual([]);
  });
});

describe("AC-22 style guards", () => {
  it("ac22_f_hard_coded_style_guard_covers_the_new_editors", () => {
    for (const f of ["GrpcEditor", "McpEditor", "SchemaForm"])
      expect(exists(`lib/components/protocols/${f}.svelte`), f).toBe(true);
    const guard = mustRead("app/ui/src/lib/styles/no-hardcoded-style.test.ts");
    const named = /describe\([^)]*components\/protocols/.test(guard);
    const perTree =
      /describe\(`source tree \$\{tree\}`/.test(guard) &&
      guard.includes("/src/lib/components/");
    expect(
      named || perTree,
      "a describe block covers components/protocols",
    ).toBe(true);
    expect(
      repoFiles("app/ui/src/lib/components/protocols").filter((p) =>
        /(Grpc|Mcp)Editor\.svelte$/.test(p),
      ),
    ).toHaveLength(2);
  });
});
