# sendrook-model

Plain data types shared by every crate (no IO, no async). Persisted structs keep unknown keys in `#[serde(flatten)] extra: Extra`; IPC types derive `specta::Type` behind the `specta` feature (bindings: [app.md](app.md)).

## Features
- `specta`: TypeScript bindings for the app.
- `gen`: fresh ids (`Id::new`, `Default for Id`) through ulid's `std` feature (rand). Without it `Id` only parses, compares and (de)serializes — `Serialize`/`Deserialize` for `Id` are hand-written so they need no ulid `serde`/`std`. `sendrook-template` depends on the model **without** `gen` so it stays free of RNG. `gen` is enabled in the normal dependencies of workspace, import, engine and app (`app/src-tauri`); http, cli and template enable it only in their `[dev-dependencies]` (tests mint ids), i18n not at all. The template purity check (`ac08_b_template_is_pure`) uses `cargo tree -p sendrook-template` per package, because `cargo metadata` unifies features across the workspace and would blame template for `gen`.

## Request side
| Type | Notes |
|---|---|
| `Workspace` | settings, `collections`, global `variables: Vec<Variable>`, `environments: Vec<Environment>`, `examples` (not serialized: loaded from files) |
| `Collection` / `Folder` | `description`, `variables`, inherited `headers: Vec<KeyValue>`, `items` |
| `Request` | method, `url` (no query), `params`, `headers: Vec<KeyValue>`, `body`, `auth`, `settings`, `description` |
| `KeyValue` | `key`, `value`, `enabled` (written only when `false`), `description?` |
| `Auth` | `Inherit` / `None` only; auth fields are not interpolated |
| `Variable` | `key`, `value`, `enabled` (only when `false`), `prompt` (only when `true`; `value` is then the prompt default), `description?` |
| `Environment` | `id`, `name`, `variables` (one `environments/<slug>.env.yaml` file) |
| `LocalState` (`.sendrook/local.yaml`) | `active_env` (workspace-wide), `windows` per window key |

## Send side
- `ResolvedRequest`: what the transport gets — variables interpolated, inheritance applied, disabled rows dropped. `headers: Vec<ResolvedHeader { name, value, origin }>`: inherited container rows first, then the request's.
- `SentRequest`: what was really written, built by `sendrook-http` after the exchange. `headers: Vec<SentHeader { name, value, origin }>` in wire order, auto headers (`HeaderOrigin::auto()`) included. A `ResolvedRequest` is the plan, a `SentRequest` the record; the Sent tab and the console show the latter.
- `HeaderOrigin { kind: HeaderOriginKind (collection|folder|request|auto), id?, name? }` travels with each header from the merge to the wire. Never infer it later from the header name or the current tree.
- `SendContext { environment: EnvironmentSelection (Active|None|Id), env_file_vars, overrides, prompt_answers, strict }`: per-send inputs that are not in the workspace. `Active` = `active_env` of `local.yaml` if that environment exists.

## Variables + templates
- `VarScopes`, lowest precedence first: `global` < `collection` < `folders` (outer → inner) < `environment` < `env_file` < `prompt` < `overrides` < `data` < `local` (`data`/`local` are always empty for now). `VarLayer` names the layer of a winning definition.
- `TemplateIssue { field: TemplateField, start, end, diagnostic }`: `TemplateField` = `Url`, `Param|Header|Form|Multipart { index, part: KvPart }`, `Body`, `BinaryPath`. Spans are UTF-8 bytes inside Rust; DTOs sent to the UI carry UTF-16 code units (`utf16_span`).
- Editor/IPC DTOs: `VariableContext { request_id, revision, variables: Vec<VariableInfo>, requests, issues }` (`VariableInfo.value` is `None` for prompt variables), `EnvironmentSnapshot { environments, globals, active, revision }`, `ItemConfig { id, variables, headers, revision }`, `InheritedHeader { name, value, origin, state: InheritedState (active|overridden|suppressed) }`, `PromptField { key, default, description }`.
- `WorkspaceEvent` carries `active_env` and `vars_revision` besides the tree diff.

## Want to change X → touch
| Want | Change |
|---|---|
| New persisted field | field with `#[serde(default, skip_serializing_if …)]`, keep `extra`; file mapping in [workspace.md](workspace.md); bump the format only when used |
| New variable layer | field on `VarScopes` + `VarLayer` → `winners` in `sendrook-template` → engine `scopes` / `row_layers` ([template.md](template.md), [engine.md](engine.md)) |
| New header origin kind | `HeaderOriginKind` → producer in engine/http → `originLabel` (UI) + `sent.ftl` |
| New template field | `TemplateField` → template `Ctx::request` → engine `field_text` (UTF-16 conversion) |

## Traps
- A crate that calls `Id::new` without enabling `gen` fails to compile only in a build where no other member enables it (features unify in a workspace build): add `gen` to the crate's own dependency line.
- `CURRENT_FORMAT_VERSION` (highest version read/written) lives here; when a feature raises the manifest version is decided in `sendrook-workspace`.

## Verify
`cargo test -p sendrook-model` (`--test m3_model --test model_serde --test m2_model`).
