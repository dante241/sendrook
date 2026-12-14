// Workspace trust in the UI: a send the engine refuses with `workspace.trust_required` asks the trust
// Alert, records the answer and sends again once; and which recent workspaces are trusted, for their marks.
import { writable, type Readable } from "svelte/store";
import type { ErrorInfo, TrustDecision, WorkspaceTrust } from "./bindings";
import { IpcError, ipc } from "./ipc";
import { settings } from "./stores/settings";

export type TrustAnswer = "trust" | "deny" | "review";

/** The trust question on display (rendered by the main window), with the function that answers it. */
export const trustQuestion = writable<{
  trust: WorkspaceTrust;
  name: string;
  answer: (a: TrustAnswer) => void;
} | null>(null);

function trustRequired(e: unknown): ErrorInfo | null {
  const info = e instanceof IpcError ? e.info : (e as ErrorInfo | null);
  return info?.code === "workspace.trust_required" ? info : null;
}

/** The workspace with its script and local command counts, from the detail of `workspace.trust_required`. */
function trustOf(detail: Record<string, string>): WorkspaceTrust {
  const count = (key: string) => Number(detail[key] ?? 0);
  return {
    state: "unknown",
    census: {
      total: count("total"),
      collection: detail.collection === "true",
      folders: count("folders"),
      requests: count("requests"),
      commands: count("commands"),
    },
    origin: detail.origin === "git" ? "git" : "folder",
  };
}

/** Resolves the question on display, if any; a newer question or a closed window answers it with null. */
let pending: ((answer: TrustAnswer | null) => void) | null = null;

/** Shows the trust Alert and resolves with the answer once it is closed (null when it was dropped). */
function ask(trust: WorkspaceTrust, name: string): Promise<TrustAnswer | null> {
  pending?.(null);
  return new Promise((resolve) => {
    const done = (answer: TrustAnswer | null) => {
      if (pending !== done) return;
      pending = null;
      trustQuestion.set(null);
      resolve(answer);
    };
    pending = done;
    trustQuestion.set({ trust, name, answer: done });
  });
}

/** Drops the question on display: its send sends nothing more. */
export function dropTrustQuestion(): void {
  pending?.(null);
}

/**
 * Runs `send`; when the engine asks for trust first, asks the user. Trust or Don't Run Scripts is
 * recorded with `workspace_trust_set` and `send` runs again, once (a second refusal is thrown);
 * Review Scripts… sends nothing and calls `review`; a dropped question sends nothing. Any other error
 * is thrown as it came. With `denyCancels` (a local command, which cannot run without trust) the deny
 * answer is a cancel: nothing is recorded or sent.
 */
export async function sendWithTrust(
  send: () => Promise<void>,
  review?: () => void,
  { denyCancels = false }: { denyCancels?: boolean } = {},
): Promise<void> {
  try {
    return await send();
  } catch (e) {
    const info = trustRequired(e);
    if (!info) throw e;
    const answer = await ask(
      trustOf(info.detail ?? {}),
      info.detail?.name ?? "",
    );
    if (answer === null || (answer === "deny" && denyCancels)) return;
    if (answer === "review") return review?.();
    await ipc.call("workspace_trust_set", {
      decision: answer satisfies TrustDecision,
      path: null,
    });
  }
  await send();
}

/**
 * The roots among `roots` that are not trusted (the engine compares them canonically). The marks are
 * a hint beside the list: when the engine cannot answer, nothing is marked rather than an error shown.
 */
async function untrustedRoots(roots: string[]): Promise<Set<string>> {
  if (roots.length === 0) return new Set();
  const trusted = await ipc
    .call("workspace_trust_roots", { roots })
    .catch(() => roots.map(() => true));
  return new Set(roots.filter((_, i) => !trusted[i]));
}

/**
 * The untrusted ones among the workspace paths last given to `track` (null until first known). Asked
 * again when the paths change and when the trusted roots in the user settings change; a reply to an
 * older question never replaces a newer one.
 */
export function untrustedMarks(): Readable<Set<string> | null> & {
  track(paths: string[]): void;
} {
  let paths: string[] = [];
  let asked = 0;
  const store = writable<Set<string> | null>(null, () => {
    let trusted: unknown = undefined;
    const stop = settings.subscribe((s) => {
      if (s?.trusted_workspaces === trusted) return;
      trusted = s?.trusted_workspaces;
      refresh();
    });
    return () => {
      stop();
      asked++;
    };
  });
  function refresh() {
    const question = ++asked;
    void untrustedRoots(paths).then(
      (set) => question === asked && store.set(set),
    );
  }
  return {
    subscribe: store.subscribe,
    track(next) {
      if (next.length === paths.length && next.every((p, i) => p === paths[i]))
        return;
      paths = next;
      refresh();
    },
  };
}
