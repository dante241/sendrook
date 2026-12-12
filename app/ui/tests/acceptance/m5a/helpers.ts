// Helpers of the script acceptance files: test results and response views with tests, a
// console world whose entries carry script log lines, the trust world (a send that asks for
// trust, `workspace_trust_*` handlers, trusted roots) and CodeMirror driving through the DOM.
// Everything goes through `data-testid`, ARIA and the mocked IPC of `../harness`.

import { fireEvent, waitFor } from "@testing-library/svelte";
import { EditorView } from "@codemirror/view";
import { expect } from "vitest";
import {
  ID,
  consoleEntry,
  consoleSummary,
  emitEvent,
  errorInfo,
  userSettings,
  type Json,
  type World,
} from "../harness";
import { warning } from "../m3/helpers";
import { bootShop, find, shopResponse } from "../m4r/helpers";

export { ID, warning };

// ---------------------------------------------------------------- tests and views

/** `TestResult`; `source` is `script` unless patched. */
export function testResult(
  name: string,
  passed: boolean,
  patch: Json = {},
): Json {
  return {
    name,
    passed,
    error: null,
    source: "script",
    owner: "Team API / Users / Echo user",
    elapsed_us: 400,
    ...patch,
  };
}

/** The three passing tests of `Echo user`, in run order. */
export function echoTests(): Json[] {
  return [
    testResult("collection ok", true),
    testResult("echoes name", true),
    testResult("status 200", true),
  ];
}

/** `Missing`: `collection ok` passes, `found` fails on the status. */
export function missingTests(): Json[] {
  return [
    testResult("collection ok", true),
    testResult("found", false, {
      error: "expected response to have status code 200 but got 404",
    }),
  ];
}

/** A Shop response view carrying `tests` (and `script_logs`, `warnings` if given). */
export function testsView(tests: Json[], patch: Json = {}): Json {
  return shopResponse({ tests, script_logs: [], ...patch });
}

/** Whether `el` shows as the selected / pressed / current one. */
export function on(el: Element | null): boolean {
  return (
    !!el &&
    [
      "aria-pressed",
      "aria-selected",
      "aria-checked",
      "aria-current",
      "data-active",
    ].some((a) => el.getAttribute(a) === "true")
  );
}

/** `a` comes before `b` in document order. */
export function before(a: Element, b: Element): boolean {
  return Boolean(
    a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING,
  );
}

// ---------------------------------------------------------------- console

/** `ConsoleScriptLog`. */
export function scriptLog(
  text: string,
  level: "log" | "info" | "warn" | "error" = "log",
  elapsedUs = 12_000,
): Json {
  return { level, text, elapsed_us: elapsedUs };
}

/** A console entry of `Echo user` with `logs`. */
export function scriptEntry(id: string, logs: Json[], patch: Json = {}): Json {
  return consoleEntry(id, {
    request_name: "Echo user",
    method: "POST",
    url: "http://127.0.0.1:1/echo?page=2",
    script_logs: logs,
    ...patch,
  });
}

/** `HH:MM` local time of a log line: entry start + the log's offset. */
export function clock(entry: Json, log: Json): string {
  const d = new Date(entry.started_unix_ms + log.elapsed_us / 1000);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** Console list/get over `entries`; summaries carry the script logs, the query and the error
 *  level also match script log lines. */
export function consoleHandlers(
  entries: Json[],
): Record<string, (a: Json) => unknown> {
  const logsOf = (e: Json): Json[] => e.script_logs ?? [];
  return {
    console_list: (a: Json) => {
      const f = a.filter ?? {};
      const q = String(f.query ?? "").toLowerCase();
      const hit = (e: Json) =>
        !q ||
        [
          e.request_name,
          e.method,
          e.url,
          e.error?.code ?? "",
          ...logsOf(e).map((l) => l.text),
        ].some((v) => String(v).toLowerCase().includes(q));
      const errored = (e: Json) =>
        e.outcome === "failed" ||
        logsOf(e).some((l) => l.level === "warn" || l.level === "error");
      const list = entries
        .filter(hit)
        .filter((e) => !f.outcome || e.outcome === f.outcome)
        .filter((e) => f.level !== "error" || errored(e))
        .map((e) => ({ ...consoleSummary(e), script_logs: logsOf(e) }));
      return {
        revision: 1,
        entries: list,
        retained_bytes: 0,
        evicted_count: 0,
      };
    },
    console_get: (a: Json) => entries.find((e) => e.id === a.id) ?? null,
  };
}

/** Shop world with the console open on `entries`. */
export async function openScriptConsole(entries: Json[]): Promise<HTMLElement> {
  await bootShop({
    consoleEntries: entries,
    consoleRevision: 1,
    handlers: consoleHandlers(entries),
  });
  await fireEvent.click(await find("console-toggle"));
  return find("console-panel");
}

// ---------------------------------------------------------------- trust

export const PAYMENTS = "/Users/demo/Work/payments-api";
export const BLOG = "/Users/demo/Work/blog";

/** `ScriptCensus` of the WorkspaceTrust artboard. */
export function census(patch: Json = {}): Json {
  return { total: 14, collection: true, folders: 1, requests: 11, ...patch };
}

/** `ErrorInfo` of `workspace.trust_required` (args as strings, like every error detail). */
export function trustRequired(
  origin: "git" | "folder" = "git",
  counts: Json = census(),
  name = "payments-api",
): Json {
  return errorInfo("workspace.trust_required", {
    name,
    total: String(counts.total),
    collection: String(counts.collection),
    folders: String(counts.folders),
    requests: String(counts.requests),
    origin,
  });
}

export interface TrustState {
  /** `TrustState` of the open workspace. */
  state: "trusted" | "unknown" | "denied";
  /** `workspace.trust_required` thrown by `request_send` while `state` is `unknown`. */
  ask: Json;
  /** Roots `workspace_trust_roots` answers `true` for. */
  trusted: Set<string>;
  /** The user settings served and updated by the trust handlers. */
  settings: Json;
  revision: number;
}

export function trustState(patch: Partial<TrustState> = {}): TrustState {
  return {
    state: "unknown",
    ask: trustRequired(),
    trusted: new Set(),
    settings: userSettings({
      onboarding_seen: true,
      recent_workspaces: [PAYMENTS, BLOG],
    }),
    revision: 1,
    ...patch,
  };
}

/** `TrustedWorkspace` row of `root`. */
export function trustedRow(root: string): Json {
  return {
    id: "01HXACCEPTW0000000000000T1",
    root,
    trusted_unix_ms: 1_700_000_000_000,
  };
}

/** Trust commands over `s`; `workspace_trust_set` updates the state, the trusted roots and the
 *  settings (announced on `settings://changed`, like any settings write). */
export function trustHandlers(
  s: TrustState,
  root = PAYMENTS,
): Record<string, (a: Json) => unknown> {
  const trust = () => ({ state: s.state, census: census(), origin: "git" });
  return {
    request_send: () => {
      if (s.state === "unknown") throw s.ask;
      return null;
    },
    workspace_trust_get: () => trust(),
    workspace_trust_set: (a: Json) => {
      const decision = a.decision;
      s.state =
        decision === "trust"
          ? "trusted"
          : decision === "deny"
            ? "denied"
            : "unknown";
      const rows: Json[] = (s.settings.trusted_workspaces ?? []).filter(
        (r: Json) => r.root !== root,
      );
      if (decision === "trust") {
        s.trusted.add(root);
        rows.push(trustedRow(root));
      } else s.trusted.delete(root);
      s.settings = { ...s.settings, trusted_workspaces: rows };
      s.revision += 1;
      const snapshot = { settings: s.settings, revision: s.revision };
      queueMicrotask(() => void emitEvent("settings://changed", snapshot));
      return trust();
    },
    workspace_trust_roots: (a: Json) =>
      (a.roots as string[]).map((r) => s.trusted.has(r)),
    settings_get: () => ({ settings: s.settings, revision: s.revision }),
  };
}

/** Marks `root` trusted outside the UI and announces the new settings. */
export function trustElsewhere(s: TrustState, root: string): void {
  s.trusted.add(root);
  s.settings = {
    ...s.settings,
    trusted_workspaces: [
      ...(s.settings.trusted_workspaces ?? []),
      trustedRow(root),
    ],
  };
  s.revision += 1;
  void emitEvent("settings://changed", {
    settings: s.settings,
    revision: s.revision,
  });
}

/** Boots the Shop world with the trust handlers over `s` (and `patch` over the world). */
export async function bootTrust(s: TrustState, patch: Partial<World> = {}) {
  return bootShop({
    ...patch,
    settings: s.settings,
    handlers: { ...trustHandlers(s), ...(patch.handlers ?? {}) },
  });
}

/** The open trust Alert. */
export async function trustAlert(): Promise<HTMLElement> {
  return find("trust-alert");
}

// ---------------------------------------------------------------- editor

/** The CodeMirror view inside `root` (an editor container or the editor itself). */
export async function editorIn(root: HTMLElement): Promise<EditorView> {
  const dom = await waitFor(() => {
    const el = root.matches(".cm-editor")
      ? root
      : root.querySelector<HTMLElement>(".cm-editor");
    if (!el) throw new Error("no CodeMirror editor");
    return el;
  });
  const view = EditorView.findFromDOM(dom);
  expect(view, "an EditorView").not.toBeNull();
  return view!;
}

/** Types `text` at the end of the editor's document, as a keystroke insertion would. */
export function typeAtEnd(view: EditorView, text: string): void {
  const end = view.state.doc.length;
  view.dispatch({
    changes: { from: end, insert: text },
    selection: { anchor: end + text.length },
    userEvent: "input.type",
  });
}
