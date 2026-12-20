# Flow: response tools — snapshots, filter, diff, examples

Everything after a send reads an immutable `ResponseSnapshot` by id; nothing re-sends and the body never crosses IPC whole.

```mermaid
sequenceDiagram
  participant V as ResponseViewer / FilterBar / DiffView (app/ui)
  participant R as createTransformRunner (response-tools.ts)
  participant C as commands/response.rs, example.rs
  participant E as Engine
  participant W as jq worker (same exe, --sendrook-transform-worker)
  Note over E: send_for_tab → snapshot S2 = current, S1 = previous (S0 released)
  V->>R: run('filter', {source: {type:'snapshot', id: view.snapshot_id}, spec})
  R->>R: job = newUlid(); cancel/close the previous run's job/document
  R->>C: response_filter {job, source, spec}
  C->>E: resolve_source → Arc<ResponseSnapshot> (held for the job)
  E->>E: JSONPath on blocking pool | jq → W (stdin: filter + body, stdout: one JSON per line), deadline transform_deadline
  E-->>R: TransformView {id, total_lines, bytes} | None (cancelled) | error
  V->>C: response_filter_text {document, start, count} (≤ 1000 lines / 256 KiB per page)
  V->>R: run('diff', {current: snapshot S2, baseline: previous S1 | {type:'example', id}})
  C->>E: response_diff → line diff → document with a Lease per side
  V->>C: response_diff_page pages; DiffView counts insert/delete by reading every page in the background
  R->>C: response_document_close when replaced or the tool closes
```

- **Rotation:** each successful send makes the new snapshot `current` and the old current `previous`; the one before is released (its files deleted once no reader holds it). `ResponseView.previous_snapshot_id` is what "Compare with previous" uses; a failed or cancelled send rotates nothing.
- **JSONPath filter vs chaining:** the filter's `json_path` (`transform.rs`) parses the whole body, runs `serde_json_path` and pretty-prints **every** match as one JSON array for the paged viewer — a display serializer, not a scalar extractor. Request chaining (`{{response("…").body.x}}`) uses the same `serde_json_path` crate but its own extraction in `chain::select` over the chain cache (exactly one match → string without quotes / compact JSON, else a warning). Keep the two separate; share only the crate.
- **Leases:** a filter document owns its text; a diff document re-looks-up a tab snapshot on every page (`Lease::Snapshot`) and dies with it (`response.document_missing`), but holds an example snapshot (`Lease::Held`).
- **Cancel / supersede:** `response_transform_cancel {job}` → `cancel_transform` cancels the token; a jq worker is killed and reaped; the job resolves `None` and the previous result stays shown. A result arriving for a stale run number is closed at once by the runner.
- **Save example:** `SaveExampleDialog` → `example_save {request, source: {type:'snapshot', id}, name, keepSensitive}` → engine strips `SENSITIVE` headers (unless kept), writes the body sidecar then the `.example.yaml` → the watcher sees an equal model (no event) → `ExampleSaved { summary, stripped_headers }`.
- **Open example:** `responses.openExample(exampleId)` → new view id → `example_open {viewId, id}` → engine installs the example snapshot under that view id (body read in place, never deleted) → `ResponseView { source: {type:'example'}, timing: null, sent: null }` → viewer pages, filters and diffs it like a live response (`example-view-badge`); `response_close {viewId}` frees it.
- **Docs:** `CollectionDocs` → `collection_docs {id, cursor, count}` (first page `cursor: null`) lists descriptions and example names in tree order.

## Want to change X → touch
| Want | Change |
|---|---|
| New filter language | `FilterLanguage` (model) → `response_filter` branch in `transform.rs` (in-process or worker) → `FilterBar.svelte` option + `viewer.ftl` |
| New diff granularity | `diff` + `Row`/`DiffKind` in `transform.rs` → `DiffPage` → `DiffView.svelte` |
| Compare against another source | new `ResponseRef` variant → `resolve_source` → `Lease` choice in `response_diff` → `baselineOf` in `DiffView.svelte` |
| Store more in an example | `Example`/`ExampleResponse` (model) → `example_save` → `examples::snapshot_of` |

## Traps
- A snapshot id is short-lived: two more sends in the tab or `response_close` → `response.snapshot_missing`; documents leasing it die too. Re-run instead of caching ids.
- Same job id twice → `response.job_exists`: always use a fresh `newUlid()` per run.
- jq needs the worker executable: the app's own exe (`run_worker_if_requested` first in `main`), in engine tests the `sendrook-transform-worker` bin via `SharedOptions.transform_worker`.
- Binary bodies are refused (`response.unsupported_body`); `response.invalid_json` carries `line`/`column` of the body, not of the filter.
- A snapshot is per tab and short-lived; nothing in chaining reads it. `{{response(...)}}` reads the engine's chain cache, which keeps its own copy of the body (see [modules/engine.md](../modules/engine.md#variables-environments-chaining)).
- Large diffs: the insert/delete summary needs one `response_diff_page` per 1000 rows; rows show before the summary is complete.

## Verify
`cargo test -p sendrook-engine --test serial --test it -- transform:: snapshots:: examples:: docs::` (ran green), `cargo test --release -p sendrook-engine --test serial perf_transform::`, `pnpm -C app/ui test src/lib/components/viewer src/lib/components/examples src/lib/components/docs` (ran green), `cargo test -p sendrook-app --features acceptance --test acceptance m2::`.
