// i18n and style guards of the GraphQL subscription / Socket.IO strings: every Fluent key of the
// contract in en and vi, every new code translated, the Socket.IO and subscription labels in vi with
// server names kept, the ack label, and the hard-coded-style guard.
//
// | Clause  | Tests |
// | AC-22.a | ac22_a_* (`cargo test -p sendrook-i18n` runs in the gate) |
// | AC-22.b | ac22_b_* |
// | AC-22.c | ac22_c_* |
// | AC-22.d | not here: the chip and ack pairs are in `contrast.test.ts`, which runs in the gate |
// | AC-22.e | ac22_e_* (the guard's own run is `pnpm -C app/ui test`) |
// | AC-22.f | not here: the full-screen vi sweep is [manual] |

import { cleanup, waitFor } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import { userSettings } from "../harness";
import { mustRead, repoFiles } from "../m4r/helpers";
import {
  emitAll,
  find,
  logRowEls,
  one,
  settle,
  text,
  tr,
} from "../m7a/helpers";
import {
  bootDialects,
  dialectMessage,
  openEvent,
  sioLive,
  subscribe,
} from "./helpers";

afterEach(async () => {
  cleanup();
  await settle(30);
});

const KEYS: Record<string, string[]> = {
  protocols: [
    "request-kind-socketio",
    "graphql-subscription-hint",
    "graphql-subscribe",
    "graphql-stop",
    "graphql-ws-group",
    "graphql-ws-url",
    "graphql-ws-url-placeholder",
    "graphql-ws-protocol",
    "graphql-ws-protocol-auto",
    "graphql-ws-protocol-transport-ws",
    "graphql-ws-protocol-legacy",
    "graphql-ws-protocol-hint",
    "graphql-ws-init",
    "sio-path",
    "sio-namespace",
    "sio-sid",
    "sio-auth",
    "sio-event",
    "sio-event-placeholder",
    "sio-args",
    "sio-ack",
    "sio-listeners",
    "sio-listener-add",
    "realtime-log-ack",
    "realtime-log-sio-open",
  ],
  sidebar: [
    "sidebar-request-new-name-socketio",
    "new-menu-request-socketio",
    "ctx-request-kind-socketio",
  ],
  palette: ["palette-cmd-new-request-socketio"],
};

/** The en values the contract fixes. */
const EN: Record<string, string> = {
  "request-kind-socketio": "Socket.IO",
  "graphql-subscription-hint": "Subscriptions run over WebSocket (graphql-ws)",
  "graphql-subscribe": "Subscribe",
  "graphql-stop": "Stop",
  "graphql-ws-group": "Subscription",
  "graphql-ws-url": "WebSocket URL",
  "graphql-ws-url-placeholder": "Same as the request URL (ws or wss)",
  "graphql-ws-protocol": "Protocol",
  "graphql-ws-protocol-auto": "Auto",
  "graphql-ws-protocol-transport-ws": "graphql-transport-ws",
  "graphql-ws-protocol-legacy": "graphql-ws (legacy)",
  "graphql-ws-init": "Init payload",
  "sio-path": "Path",
  "sio-namespace": "Namespace",
  "sio-sid": "Session ID",
  "sio-auth": "Auth payload",
  "sio-event": "Event",
  "sio-event-placeholder": "Event name",
  "sio-args": "Arguments (JSON array)",
  "sio-ack": "Ack",
  "sio-listeners": "Listeners",
  "sio-listener-add": "Add listener",
  "sidebar-request-new-name-socketio": "New Socket.IO Request",
  "new-menu-request-socketio": "Socket.IO",
  "ctx-request-kind-socketio": "Socket.IO",
  "palette-cmd-new-request-socketio": "New Socket.IO request",
};

const CODES = [
  "graphql.operation_not_found",
  "graphql.init_payload_invalid",
  "graphql.ack_timeout",
  "graphql.subscription_rejected",
  "graphql.subscription_error",
  "sio.handshake_failed",
  "sio.open_invalid",
  "sio.connect_error",
  "sio.connect_timeout",
  "sio.ping_timeout",
  "sio.packet_invalid",
  "sio.emit_invalid",
  "sio.payload_too_large",
  "sio.auth_invalid",
  "session.cmd_unsupported",
  "sio.ack_timeout",
  "import.value_coerced",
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
  });

  it("ac22_a_en_values_are_the_contract_ones_without_em_dash", () => {
    for (const [k, v] of Object.entries(EN)) expect(tr("en", k), k).toBe(v);
    expect(tr("en", "realtime-log-ack", { id: 12 })).toBe("ack 12");
    expect(
      tr("en", "realtime-log-sio-open", { namespace: "/admin", sid: "s-1" }),
    ).toBe("/admin · sid s-1");
    for (const wanted of Object.values(KEYS))
      for (const k of wanted)
        for (const lang of ["en", "vi"])
          expect(
            tr(lang, k, { id: 1, namespace: "/", sid: "s-1" }),
            `${lang} ${k}`,
          ).not.toContain("—");
  });

  it("ac22_b_every_new_code_has_an_errors_ftl_key_in_en_and_vi", () => {
    for (const lang of ["en", "vi"]) {
      const have = new Set(keys(mustRead(`locales/${lang}/errors.ftl`)));
      for (const code of CODES)
        expect(
          have.has(code.replaceAll(".", "-")),
          `${lang} errors.ftl lacks ${code}`,
        ).toBe(true);
    }
  });
});

describe("AC-22 editors in vi", () => {
  /** `key`'s vi text is on screen and differs from en, whose text is not. */
  function translated(root: HTMLElement, ids: string[]) {
    const all = text(root);
    for (const id of ids) {
      const v = tr("vi", id);
      const e = tr("en", id);
      expect(v, `vi ${id} differs from en`).not.toBe(e);
      expect(all, `vi ${id}`).toContain(v);
      expect(all.split(v).join(""), `en ${id}`).not.toContain(e);
    }
  }

  it("ac22_c_socketio_editor_in_vi_keeps_server_names", async () => {
    await bootDialects({ settings: vi() });
    await sioLive();
    const editor = await find("realtime-editor");
    await waitFor(() =>
      translated(editor, [
        "sio-event",
        "sio-args",
        "sio-ack",
        "sio-path",
        "sio-namespace",
      ]),
    );
    await waitFor(() => expect(logRowEls()).toHaveLength(4));
    const log = text(one("message-log"));
    expect(log).toContain("notify");
    expect(log).toContain('[{"room":"ops","n":1}]');
    expect(log).toContain(
      tr("vi", "realtime-log-sio-open", { namespace: "/admin", sid: "s-1" }),
    );
  });

  it("ac22_c_subscribe_and_stop_are_in_vi", async () => {
    await bootDialects({ settings: vi() });
    const tab = await subscribe();
    const run = await find("graphql-run");
    expect(tr("vi", "graphql-stop")).not.toBe(tr("en", "graphql-stop"));
    await emitAll(tab, [openEvent()]);
    await waitFor(() => expect(text(run)).toBe(tr("vi", "graphql-stop")));
    await emitAll(tab, [
      { type: "closed", code: 1000, reason: null, by: { kind: "client" } },
    ]);
    await waitFor(() =>
      expect(text(one("graphql-run"))).toBe(tr("vi", "graphql-subscribe")),
    );
    expect(tr("vi", "graphql-subscribe")).not.toBe(
      tr("en", "graphql-subscribe"),
    );
  });

  it("ac22_c_ack_label_reads_ack_12", async () => {
    await bootDialects();
    await sioLive([
      dialectMessage(5, "received", "ack", '["ok"]', { ack_id: 12 }),
    ]);
    await waitFor(() => {
      const acks = Array.from(
        document.querySelectorAll('[data-testid="message-log-ack"]'),
      ).map(text);
      expect(acks).toContain("ack 12");
    });
  });
});

describe("AC-22 style guards", () => {
  it("ac22_e_hard_coded_style_guard_covers_the_protocol_components", () => {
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
      repoFiles("app/ui/src/lib/components/protocols").some((p) =>
        p.endsWith(".svelte"),
      ),
    ).toBe(true);
  });
});
