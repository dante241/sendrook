# sendrook-report (report formatters)

`crates/report`, layer L5 feature: the text of every report file and JSON document the CLI and the app write. Depends on `sendrook-engine` (`EngineError`, `send_doc`, `i18n::Translator`), `sendrook-model`, `serde_json`. Nothing in engine depends on it; callers import it as `use sendrook_report as report;` (CLI `main.rs`, `run.rs`, `load.rs`, `rpc.rs`; app `commands/run.rs`, `commands/load.rs`). Text is built here, never in the CLI, because the CLI may not hold format text (`no_hardcoded.rs`).

## Shape
| File | Owns |
|---|---|
| `lib.rs` | `RUN_SCHEMA` (`sendrook.run/1`), `LOAD_SCHEMA` (`sendrook.load/1`), `GRPC_SCHEMA` (`sendrook.grpc/1`), `MCP_SCHEMA` (`sendrook.mcp/1`); re-exports `SEND_SCHEMA`, `send_error_json`, `set_send_error` from `sendrook_engine::send_doc`; `write_run_report(report, kind, path, &Translator)` (creates parent folders; `run.report_write {path, message}`), `write_load_report(report, kind, path, &Translator)` (`Junit` → `report.unsupported {kind}`), `run_json`, `run_error_json`, `run_junit` (hand-written XML, `escape` / `attr`), `load_json` (shared `with_schema`), `grpc_json` / `grpc_text`, `mcp_json` / `mcp_text`, `call_error_json(schema, error)`, `default_report_path`, `default_load_report_path` |
| `html.rs` | `run_html(&RunReport, &Translator)`, `load_html(&LoadReport, &Translator)`: one self-contained file (strict CSP meta, one static `<style>`, inline SVG charts, no script/link/external asset), labels from `report.ftl`, `<html lang>` = `Translator::lang()`; every user string through `escape` / `attr` |

What stays in the engine: the single-send document (`send_doc.rs`: `SEND_SCHEMA`, `send_error_json`, `set_send_error`, `Engine::{send_json, send_json_blocking, send_error_json_blocking, request_kind_blocking, grpc_call_blocking, mcp_once_blocking}`) because it reads the response body and spill files, and `EngineError::diagnostic`. Mock JSON lines (`sendrook.mock/1`) are in `sendrook_mock::report` ([mock.md](mock.md)). Chart axes come from `sendrook_engine::chart::axis` (stored on `LoadReport.axis`).

## Behaviour
- **Run reports** (`lib.rs`): `run_json` = `{"schema": "sendrook.run/1", …serde of RunReport}` (key order kept, `serde_json` `preserve_order`); `run_error_json(e)` = `{schema, error}`; `run_junit`: `<testsuites>` with totals, one `<testsuite name=path iteration=i>` per item, one `<testcase>` per test (`<failure type="AssertionError">`), plus one `<testcase name=item>` with `<error type="<code>">` for an item error; times in seconds with 3 decimals; `escape` drops control characters except tab/LF/CR and U+FFFE/U+FFFF. `default_report_path(dir, name, unix_ms, kind)` = `dir/<slug>-<YYYYMMDD-HHMMSS UTC>.{xml,json,html}` (`slug` `[a-z0-9-]`, `run` when empty; `stamp` from `civil_from_days`, no time crate).
- **HTML reports** (`html.rs`): `run_html` / `load_html` take the `Translator` of the reader (CLI: `--lang`; app: `Engine::user_lang`); `write_*_report` passes it on for `ReportKind::Html` only. `default_load_report_path(dir, name, unix_ms, kind)` = `dir/<slug>-load-<stamp>.{json,html}`. `load_json` = `{"schema": "sendrook.load/1", …serde of LoadReport}` (shared `with_schema`).
- **Single send as JSON** (engine `send_doc.rs`, `Engine::send_json(id, ctx, cancel)`): `request_name`, then `run(.., None, ..)`; document `{schema: "sendrook.send/1", request {id, name}, cancelled, response {status, reason, version, url, headers, body {encoding: utf8|base64, text}, size, timing}, sent, tests, script_logs, warnings, error}` — `sent` and headers via `redact_exchange`, tests/logs/warnings re-scrubbed after it, body read from memory or the spill file, then `discard`. `Err` only when a spilled body cannot be read; a send error / cancel is inside the document. `send_error_json(request, &Diagnostic)` is the same document for a failure before sending (`request: null` when the request file never opened); `set_send_error` adds a later error (cookie jar save) keeping an earlier one. `report::diagnostic(e)` = `Diagnostic { code, args, message }` (English message).

## Want to change X → touch
| Want | Change |
|---|---|
| New report format or JSON document | renderer here (never the CLI) → CLI `write_reports` / `send` / `load` and app `run_export` / load export |
| New HTML report section | `run_html` / `load_html` in `html.rs` (escape every user string) → `report-*` keys in `locales/{en,vi}/report.ftl` |
| New field in the send document | engine `send_doc.rs` (it reads the body), not this crate |

## Traps
- A report or JSON document is built from what `redact_exchange` returned; scrub every other string of the send (tests, logs, warnings, error args) with the same `Secrets` **after** that call, or a `Set-Cookie` value leaks through a script log.
- `write_load_report` with `ReportKind::Junit` is `report.unsupported`, not an empty file.

## Verify
`cargo test -p sendrook-engine --test runner load_report` and `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a -- m5b:: m6a::` (engine tests use this crate as a dev-dependency); CLI `cargo test -p sendrook-cli --test run_cli`; layer pin: `cargo test -p sendrook-engine --test layering moved_report`.
