# sendrook-workspace

Pure-model tree (`sendrook_model::Workspace`) ⇄ YAML files. Entry points: `create`, `open`, `save`, `read_request_file`, `read_local` / `write_local`, `write_example_body`, `example_rel_paths`; result of open/create is `Opened { workspace, file_index, read_only, warnings }`.

## Layout
`MANIFEST` (`sendrook.yaml`: id, name, format_version, settings, global `variables`, collection `order`) · `COLLECTIONS`/`<slug>/COLLECTION_META` (+ `variables`, `headers`) · folder dir + `FOLDER_META` (+ `variables`, `headers`) · `<slug>` + `REQ_EXT` · examples `<req-stem>.<name-slug>` + `EXAMPLE_EXT` with the body sidecar `BODY_EXT` next to their request · environments `ENVIRONMENTS_DIR/<slug>` + `ENV_EXT` (`environments/dev.env.yaml`). `order:` lists child **slugs**. `ensure_gitignore` adds each line of `GITIGNORE_LINES` (`.sendrook/`, `.env`) that `.gitignore` lacks, each independently and once, so an older workspace gains `.env` on its next save. `.sendrook/local.yaml` (`LocalState`) holds per-checkout UI state, including the workspace-wide `active_env`. The root `.env` is never read here; the engine reads it on each send.

## Example files + `format_version: 2`
```yaml
# collections/users/list-users.success.example.yaml
id: 01J…            # example id
request_id: 01J…    # owning request
name: Success
response:
  status: 200
  reason: OK
  version: HTTP/1.1          # or HTTP/2
  headers:                   # [name, value] pairs, wire order, duplicates kept
    - [Content-Type, application/json]
  body:
    type: file
    path: collections/users/list-users.success.example.body   # root-relative, `/` separators
```
- The body is never inline: bytes live in the `.example.body` sidecar, copied as received (`write_example_body`, atomic). Unknown keys at the top and under `response` survive load → save (`Example.extra`, `ExampleResponse.extra`).
- An example that spec sync drew from the spec carries `openapi: {generated: true}` at the top (`Example.extra`, kept like any unknown key, no format bump); mock servers skip such examples ([mock.md](mock.md#traps)). Saved mock servers are not workspace files: they live in user settings (`UserSettings.mock_servers`).
- `Workspace.examples: BTreeMap<Id, Example>`; `Request`, `Folder`, `Collection` carry `description` (Markdown, plain string field in their YAML).
- `save` raises the manifest to `EXAMPLE_FORMAT_VERSION` (2) as soon as the workspace has an example.

## Variables, headers, environments + `format_version: 3`
```yaml
# environments/dev.env.yaml          (sendrook.yaml / _collection.yaml / _folder.yaml use the same `variables:` rows)
id: 01J…
name: Dev
variables:
  - key: host
    value: http://localhost:8080
  - key: otp
    value: '000'          # prompt default
    enabled: false        # written only when false
    prompt: true          # written only when true
    description: one-time code
```
- Container `headers:` (in `_collection.yaml` / `_folder.yaml`) are `KeyValue` rows like a request's; inheritance happens in the engine ([engine.md](engine.md)).
- Environment file name = slug of its name (`Plan::environments`, same `assign` as requests with `ENV_EXT`; `Dev!` next to an existing `dev.env.yaml` → `dev-2.env.yaml`). Renaming moves the file; the `id` stays. A renamed environment whose new path no indexed file holds is written first and its old file removed last, so every path holds old or new bytes.
- `Loader::environments` reads `environments/*.env.yaml` in file-name order; a file that does not parse is a `workspace.parse` warning (file + line), stays on disk, is not owned, and the other environments still load.
- `CREATE_FORMAT_VERSION` = 1. `save` raises the manifest to `VARS_FORMAT_VERSION` (3) once `uses_vars` is true (global/collection/folder variables, container headers or any environment). The version never goes down (`FileIndex` remembers the version read), even after those fields are removed. A build that knows a lower version opens such a workspace read-only (`workspace.format_too_new`) instead of dropping files on save. (`CURRENT_FORMAT_VERSION` is 4 since M3B, below.)
- Unknown keys at the top of an environment file, in variable rows and in container header rows are kept (`extra`). YAML **comments** are not: a file is re-serialized from the model and rewritten when its bytes differ.

## How it works
- **Open:** `Loader::items` reads children listed in `order`, then extra files sorted by name; `Loader::claim` keeps the first file per id. `Loader::children` notes `*.example.yaml` files; `Loader::examples` loads them last: an example whose request is not in the tree is an orphan (`workspace.example_orphan`, left on disk, not owned); a missing sidecar → `workspace.example_asset_missing` (example still loads). Then `Loader::environments`. Other warnings: `workspace.order_missing_file`, `workspace.duplicate_id`, `workspace.format_too_new` (args `found`, `supported`).
- **Save:** `Plan::node` walks the tree (container `variables`/`headers` go into `NodeFile`, globals into `ManifestFile`), `Plan::examples` places example YAML next to the request's (new) file (`example_fits` keeps the old name, `example_fresh` adds `-2`, `-3`…), `Plan::environments` places environment files, `Plan::assign` gives slugs only to items without a known path (`slug.rs`). Order inside `save_with`: moves (requests, containers, environments and example bodies; never onto a path another pending item still owns; a cycle steps one source `aside` to `.tmp-<id>…`, a name `open` still loads) → collect files of removed items and bodies of removed examples (only paths in `FileIndex`) → `write_if_changed` (temp file in same dir → fsync → rename) → `drop_files` (the collected files, to the bin or deleted) → remove empty dirs.
- `FileIndex`: id → file (`path(id)`, environments included), file → fingerprint (`changed_on_disk` tells the engine someone else wrote since), example id → owned body file, and the manifest version.
- **Dropped files → Trash:** `save` deletes the files it drops directly; `save_with(ws, dir, index, bin)` hands them to a `TrashBin` (`trash.rs`; `OsTrash` = OS Trash via the `trash` crate, on macOS through `NSFileManager`, never Finder/AppleScript) once the new state is written (`drop_files`). Only known regular files go, never a directory. A failing bin falls back to deleting, with one `workspace.trash_unavailable` warning per file (returned); a file that cannot be deleted either makes the save write back the files already handed over, then fail.
- Example writes go body first: the engine calls `write_example_body` at `example_rel_paths(..).1`, then `save`s the YAML; a failed YAML save removes the body.

## Auth, secret rows + `format_version: 4`
```yaml
# collections/api/_collection.yaml            (folders and requests use the same `auth:` key)
auth:
  type: bearer            # inherit (default, not written) | none | basic | bearer | api_key | digest | oauth2 | aws_sigv4 | jwt | oauth1
  token: '{{api_token}}'
variables:
  - key: api_token
    value: ''             # a secret row never holds its value
    secret: true          # written only when true
```
- `on_disk` blanks the value of every `secret: true` row on save (manifest, `_collection.yaml`/`_folder.yaml`, environment files). The value lives in the engine's secret store ([engine.md](engine.md#auth-secrets-oauth2-cookies-network)).
- A hand-edited secret row with a value: `Loader::scrub_secrets` drops the value on open with warning `vars.secret_in_file {name, path}`; the next save writes `''`.
- `save` raises the manifest to `AUTH_FORMAT_VERSION` (4) once `uses_auth` (an auth other than `Inherit`/`None` on a collection, folder or request — `Auth::is_basic_or_none`) or `uses_secrets` (any secret row at any scope) is true; never lowered, older builds open it read-only.
- The age fallback file `.sendrook/secrets.age` is already covered by the `.sendrook/` gitignore line; the workspace crate never reads it.

## Scripts + `format_version: 5`
```yaml
# collections/team-api/users/echo-user.req.yaml   (_collection.yaml / _folder.yaml use the same `scripts:` key)
scripts:
  pre_request: |          # each block written only when non-empty; empty `Scripts` = no key
    pm.request.headers.add({key: "X-Trace", value: "t-1"});
  post_response: |
    pm.test("status 200", () => pm.response.to.have.status(200));
```
- `to_yaml` writes multi-line scripts as literal blocks, so files diff line by line and round-trip byte for byte (`"`, `\`, tabs, trailing blank lines).
- `save` raises the manifest to `SCRIPTS_FORMAT_VERSION` (5) only when `uses_scripts` (a non-empty pre-request or post-response block anywhere); a workspace without scripts keeps its version, and its files keep their bytes.
- **M4 Postman arrays:** a node whose `scripts:` is a Postman `event[]` (written by M4 import into `extra.scripts`) reads through the lenient `Scripts` deserializer into typed blocks in memory; events of other kinds stay in `postman_events` with one `workspace.script_kept {location, listen}` each (`Loader::warn_kept`). Open writes nothing; `Plan::put` keeps a file whose content is unchanged (`Plan::on_disk`: same fingerprint, and the same model once re-read), so only an item that is saved again is rewritten in the typed form.
- A request file whose `scripts:` is neither a map nor an event array (`bad_scripts`) is a `workspace.parse` warning for that file (`unparsed`), left on disk; the other items open.

## Assertions + `format_version: 6`
```yaml
# collections/team-api/users/echo-user.req.yaml   (requests only; no container rows)
assertions:
- target:
    kind: status            # status | header {name} | response_time | json_path {path} | schema {path} | openapi {path}
  op: eq                    # eq | ne | gt | lt | contains | matches
  expected: "200"
- target:
    kind: schema
    path: schemas/user.json # relative to the workspace root
  op: eq
  expected: ""
  enabled: false            # written only when false
```
- `Request.assertions` is a plain serde field (no special file mapping); the key is written only when the list is non-empty, so a request without rows keeps its bytes.
- `save` raises the manifest to `ASSERTIONS_FORMAT_VERSION` (6) only when `uses_assertions` (some request at any depth has at least one row, enabled or not); a workspace with scripts but no rows stays 5, an emptied list never lowers the version.

## Protocols + `format_version: 7`
```yaml
# collections/team-api/countries.req.yaml
kind: graphql               # http (default, not written) | graphql | websocket | sse | grpc | mcp | socketio | mqtt | soap
method: POST
url: https://countries.example/graphql
body:
  type: graphql
  query: "query Countries { countries { code } }"
  variables: '{"first": 10}' # JSON text; written only when non-empty
  operation_name: Countries
---
# collections/team-api/ticker.req.yaml
kind: websocket
method: GET
url: wss://ticker.example/ws
realtime:
  ping_interval_s: 30
  reconnect: true
  messages:
  - name: subscribe
    format: json            # text | json | binary (base64)
    text: '{"op":"subscribe"}'
```
- `kind`, `body.type: graphql` and `realtime` are plain serde fields of `Request` ([model.md](model.md#request-kinds--live-sessions-protocolrs)); an HTTP request keeps its bytes.
- `save` raises the manifest to `PROTOCOLS_FORMAT_VERSION` (7) only when `uses_protocols` (some request is not HTTP or has a GraphQL body); raise-only, like every other format step — turning the last GraphQL request back into HTTP leaves 7.
- A request file whose `kind` or `body` does not parse (an unknown kind or `body.type`, `Loader::bad_protocol`) is a `workspace.parse` warning for that file, left on disk; the other items open.

## gRPC/MCP + `format_version: 8`
```yaml
# collections/rpc/greeter-sayhello.req.yaml
kind: grpc
url: grpc://{{grpcHost}}     # grpc:// cleartext h2, grpcs:// TLS
grpc:
  source:
    type: reflection          # or: type: proto, files: [protos/greeter.proto], import_paths: [protos]
  method: helloworld.Greeter/SayHello
  message: '{"name": "{{who}}"}' # JSON text, may hold templates
# collections/rpc/local-tools.req.yaml
kind: mcp                     # transport http: the server URL is the request's url
mcp:
  transport:
    type: stdio               # or: type: http
    command: npx -y @modelcontextprotocol/server-filesystem ./
    env: []                   # rows like headers; written only when non-empty
    cwd: tools                # relative to the root; written only when set
  call:                       # the call last made, written once there is one
    kind: tool                # tool | resource | prompt
    name: search_files        # the URI for a resource
    arguments: '{"pattern": "*.md"}'
```
- `grpc` / `mcp` are plain serde fields of `Request` (`GrpcSpec`, `McpSpec`, [model.md](model.md#request-kinds--live-sessions-protocolrs)); each keeps unknown keys in `extra`.
- The version a kind needs is `RequestKind::min_format_version` (7 for GraphQL / WebSocket / SSE, 8 for gRPC / MCP, 9 for Socket.IO, 10 for MQTT / SOAP); `kinds_format_version` takes the highest over every request and `save` raises the manifest to it (`RPC_FORMAT_VERSION` = 8). It is keyed on `kind`, not on the blocks: a `grpc:` / `mcp:` block left on a request turned back into HTTP does not raise the version (the block is kept for switching back).
- An app older than format 8 opens such a workspace read-only (`workspace.format_too_new` on save).

## Socket.IO, GraphQL subscriptions + `format_version: 9`
```yaml
# collections/live/notifications.req.yaml
kind: socketio
url: '{{sioUrl}}/admin'          # the URL path is the namespace
socketio:
  path: /socket.io/              # written only when set; empty = /socket.io/
  auth: '{"token": "{{apiKey}}"}' # JSON object text sent with CONNECT, may hold templates
  listeners: [notify]
  messages:                      # saved emits
    - name: join
      event: join
      args: '["room-1"]'         # JSON array text, no templates
      ack: true
  reconnect: false               # written only when set; absent = on
---
# collections/live/prices.req.yaml
kind: graphql
method: POST
url: https://api.example.com/graphql
body:
  type: graphql
  query: "subscription OnPrice { price { value } }"
graphql_ws:                      # any kind may carry it; only a subscription uses it
  url: wss://api.example.com/graphql # empty = the request URL with ws/wss
  protocol: legacy               # auto (default, not written) | transport_ws | legacy
  init_payload: '{"authorization": "Bearer {{apiKey}}"}'
```
- `socketio` / `graphql_ws` are plain serde fields of `Request` (`SocketioSpec`, `GraphqlWsSpec`, [model.md](model.md#request-kinds--live-sessions-protocolrs)); each keeps unknown keys in `extra`.
- `save` raises the manifest to `WS_DIALECTS_FORMAT_VERSION` (9) for a `kind: socketio` request (through `kinds_format_version`) or for any request with a `graphql_ws` block (`uses_graphql_ws`, whatever its kind: a GraphQL subscription itself needs no more than 7). Raise-only: removing the last one leaves 9.
- An app older than format 9 opens such a workspace read-only (`workspace.format_too_new` on save).

## MQTT, SOAP + `format_version: 10`
```yaml
# collections/iot/sensors.req.yaml
kind: mqtt
url: mqtts://broker.example.com  # mqtt (1883) | mqtts (8883) | ws / wss (subprotocol mqtt)
mqtt:
  version: v311                  # v5 (default, not written) | v311
  client_id: 'sendrook-{{user}}' # empty = assigned by the broker (v5)
  clean_start: false             # absent = true
  keep_alive_s: 30               # absent = 60, 0 = off
  session_expiry_s: 3600         # v5 only
  will: { topic: devices/offline, payload: '{"id": 1}', qos: 1, retain: true }
  subscriptions:
    - filter: sensors/+/temp
      qos: 2
  messages:                      # saved publishes
    - name: ping
      topic: sensors/1/cmd
      payload: '{"op": "ping"}'
      format: json               # text (default) | json | binary (base64)
      qos: 1
  reconnect: false               # absent = on
---
# collections/legacy/convert.req.yaml
kind: soap
method: POST
url: https://example.com/currency.asmx
body:
  type: raw
  lang: xml
  text: "<soap:Envelope …>…</soap:Envelope>"
soap:
  wsdl: '{{base}}/currency.asmx?wsdl' # URL or workspace-relative file
  service: CurrencyService
  port: CurrencySoap
  operation: Convert
  version: soap12                # soap11 (default, not written) | soap12
  action: http://example.com/Convert
```
- `mqtt` / `soap` are plain serde fields of `Request` (`MqttSpec`, `SoapSpec`, [model.md](model.md#request-kinds--live-sessions-protocolrs)); each keeps unknown keys in `extra` and stays on the request when its kind changes.
- `save` raises the manifest to `MQTT_SOAP_FORMAT_VERSION` (10) for a `kind: mqtt` or `kind: soap` request (through `kinds_format_version`); keyed on `kind`, so an `mqtt:` / `soap:` block left on a request of another kind does not raise it. Raise-only.
- An app older than format 10 opens such a workspace read-only (`workspace.format_too_new` on save).

## Plugin auth + `format_version: 11`
```yaml
# collections/api/me.req.yaml   (collections and folders use the same `auth:` key)
auth:
  type: plugin
  plugin: token-auth          # plugin id
  auth_type: token            # an auth type the plugin's manifest provides
  fields:                     # manifest field keys → values ({{vars}} allowed)
    token_url: 'http://localhost:8080/token'
```
- `Auth::Plugin(PluginAuth { plugin, auth_type, fields, extra })` ([model.md](model.md), [plugin.md](plugin.md#kinds-and-where-they-are-called)). The plugin itself is per machine and never stored in the workspace: a teammate without it gets `plugin.not_installed` when sending.
- `CURRENT_FORMAT_VERSION` = 11. `save_with` raises the manifest to `PLUGIN_FORMAT_VERSION` (11) when `uses_plugin_auth(ws)` (a plugin auth on any collection, folder or request). Raise-only.
- An app older than format 11 opens such a workspace read-only (`workspace.format_too_new` on save).

## Spec files (`specs/`)
Module `specs.rs` (`pub mod specs`, re-exported): raw OpenAPI files under `SPECS_DIR` (`specs/`). They are **not** part of the model: `open` / `save` never read, write or index them, and nothing here parses them (that is `sendrook-spec`, [spec.md](spec.md)). Engine side: [engine.md](engine.md#spec-design-api-design-window).
- `list_specs(root) -> Vec<SpecFile { path, bytes }>`: every `yaml` / `yml` / `json` file under `specs/`, recursive, sorted by `path` (`specs/…`, `/`-separated); hidden files and directories (so `.tmp*` temp files) and symlinks leaving the root are skipped.
- `read_spec(root, path) -> (text, revision)`: `path` must be a file under `specs/` without `.` / `..` parts, resolved through symlinks to a file inside the root (`resolve`; else `spec.path_invalid` / `spec.not_found`); larger than `SPEC_FILE_LIMIT` (50 MiB) → `spec.too_large {bytes, max}`; not UTF-8 → `spec.not_utf8`.
- `write_spec(root, path, text, expected) -> revision`: with `expected`, the bytes on disk must still have that revision (else `spec.changed_on_disk`, nothing written); then `write_atomic`. `None` overwrites.
- `spec_revision(bytes)`: 16 hex digits of the workspace `fingerprint`, in memory only (never stored).
- `create_spec(root, name, text)`: `specs/<slug of name>.yaml`, `-2`, `-3`… when taken. `rename_spec(root, path, name)`: same folder, extension kept, a taken target → `spec.exists`. Names that are blank or hold `/`, `\`, `..` or a control character → `spec.path_invalid` (`name_slug`).
- `trash_spec(root, path, bin)`: through `drop_files`, so the OS trash when the engine has a bin, else deleted.
- `FileIndex::format_version`: the manifest version as last read or written (the engine copies it into the model after a save).

## Template files (`templates/`)
Module `templates.rs` (`pub mod templates`, re-exported like `specs`): request templates and snippets under `TEMPLATES_DIR` (`templates/`), shared through git with the workspace. Like `specs/`, they are **not** part of the model: `open` / `save` never read or write them, and the folder never raises `format_version`. Engine side: [engine.md](engine.md#request-templates-and-snippets).
- Files, one level, not hidden (`is_template_file(path)`, the one rule of listing and of the watcher): `templates/<slug>.req.yaml` (`REQUEST_TEMPLATE_EXT`, a `Request` written with `to_yaml`, same shape as a collection request file) and `templates/<slug>.snippet.yaml` (`SNIPPET_EXT`, a `SnippetDef { name, description?, headers?, body? }`; `headers` empty and `None` fields are not written). The model wraps both as `TemplateContent::{Request, Snippet}` (tag `kind`).
- `list_templates(root) -> (Vec<(path, TemplateContent)>, warnings)`: sorted by path; a file that does not parse → `request_template.parse {path}` and skipped; `templates/` resolving outside the root → empty list; a file symlinked out of the root is skipped.
- `read_template(root, path)`: `path` must pass `is_template_file` and resolve (through symlinks) to a file inside the root (`resolve`; else `request_template.path_invalid` / `request_template.not_found`).
- `write_template(root, name, content, replace) -> path`: file `templates/<slug of name>` + the extension of the kind; the `name` inside the file becomes `name`; an existing file is replaced only with `replace` (else `request_template.exists {name}`); `templates/` is created when missing and refused (`request_template.path_invalid`) when it, or its nearest existing ancestor, leaves the root. `write_atomic`; bytes are deterministic (write → read → write gives the same bytes).
- `rename_template(root, path, name) -> path`: rewrites the file at the new slug with the new name, then removes the old one; a taken target → `request_template.exists`. Names that are blank or hold `/`, `\`, `..` or a control character → `request_template.name_invalid {name}` (`name_slug`).
- `trash_template(root, path, bin)`: through `drop_files` (OS trash with a bin, else deleted); a symlink goes itself, its target stays.
- `template_revision(bytes)`: as `spec_revision`, in memory only.

## Want to change X → touch
| Want | Change |
|---|---|
| New persisted field | add to the model struct (keep `#[serde(flatten)] extra`); `NodeFile`/`ManifestFile` only for container/manifest meta |
| New per-environment / per-container field | model `Environment` / `Collection` / `Folder` → `NodeFile`/`ManifestFile` mapping in `open` + `Plan::node` → `uses_vars` if it needs format 3 → engine `config::vars_changed` + `watch::merge` so the change bumps `vars_revision` |
| New file kind / layout change | constants at top of `lib.rs`, `Plan::node`, `Loader::children`, `aside`; bump `CURRENT_FORMAT_VERSION` and raise the manifest version only when the workspace uses the feature (see `EXAMPLE_FORMAT_VERSION`, `VARS_FORMAT_VERSION`) |
| New example field | `Example` / `ExampleResponse` in `crates/model/src/example.rs` → engine `example_save` / `summary` |
| New warning | build a `Diagnostic` with a stable code + args → `WARNING_CODES` + `errors.ftl` (see [i18n.md](i18n.md)) |
| Where dropped files go | a `TrashBin` impl passed to `save_with` (the engine holds it, see [engine.md](engine.md)) |
| New script field | `Scripts` (model, [model.md](model.md)) → `uses_scripts` if it needs format 5 → `NodeFile.scripts` for containers |
| New request kind / protocol field | model `RequestKind` (+ its `min_format_version`) / `RealtimeSpec` / `GrpcSpec` / `McpSpec` / `SocketioSpec` / `GraphqlWsSpec` (keep `extra`) — a field inside an existing kind's block needs no new version; a new kind that older apps cannot read needs a new `*_FORMAT_VERSION` (like `WS_DIALECTS_FORMAT_VERSION`), `CURRENT_FORMAT_VERSION` bumped and its `min_format_version`; a new block any kind may carry needs its own `uses_*` check in `save_with` (like `uses_graphql_ws`); add to `uses_protocols` only when the new thing can appear on an HTTP request |
| New assertion field / target | `Assertion` / `AssertTarget` (model; keep `extra`) — format 6 already covers any row; a new on-disk meaning needs a new `*_FORMAT_VERSION` + `uses_*` check in `save_with` |
| New `Auth` variant | model `Auth` (keep `extra`) → a new `*_FORMAT_VERSION` + `uses_*` check in `save_with` when older apps cannot read it (like `PLUGIN_FORMAT_VERSION` / `uses_plugin_auth`), `CURRENT_FORMAT_VERSION` bumped |
| New folder of workspace files outside the model (like `specs/`, `templates/`) | its own module with a path rule (`is_*_file`), symlink checks (`resolve`) and a revision fn; no `format_version` change; the engine watcher must split the folder off before the reload ([engine.md](engine.md#watcher-reload--events)) |

## Traps
- A rename cycle interrupted mid-save leaves a `.tmp-<id>` file/dir (`.tmp-<id>.env.yaml` for an environment); `open` loads it and the next save renames it home.
- A blocked source whose path differs from another item's new path only by case is not deleted on Linux (avoids deleting the fresh file on macOS); next open warns `workspace.duplicate_id`.
- `save` refuses (`workspace.format_too_new`) before touching disk when the manifest is from a newer version.
- A save must not rewrite an unchanged file just because the model serializes it differently (Postman arrays vs typed scripts): `Plan::put` compares with `Plan::on_disk` first; dropping that check makes every open-then-save of an M4 workspace rewrite files and lose byte identity.
- Only the sidecar next to the example YAML is owned: a hand-edited `body.path` pointing elsewhere is never moved or deleted (the engine also refuses to read it outside the root).
- `.env` and `.sendrook/` are gitignored separately: never assume one line implies the other.
- A request template file looks like a collection request file (`*.req.yaml`, with an `id`) but is not an item: `open` loads requests only from `collections/`, so a template is never in `FileIndex`, and its `id` is replaced whenever a request is made from it (engine `renew`). Never load `templates/` through `Loader`.
- An empty secret value in the model is normal (the store holds it): never treat `value: ''` of a `secret: true` row as "cleared". Store entries are the engine's job (`write_vars` deletes entries of secret rows that disappeared, before saving; values only enter through `secret_set` / `secret_extract`).
- Conflict markers left by a merge or pull: `Loader::read` falls back to `conflict::ours` only when the plain parse fails, and every loaded file must go through `Loader::read` (a new file kind read with a bare `from_yaml` would make `open` fail, and the engine's watcher reload drops a failed `open` silently, so the app would keep the pre-pull model). The `workspace.git_conflict` warning names the path; the ours side is in memory only until the next save rewrites the file without markers ([git.md](git.md)).

## Verify
Spec files: `cargo test -p sendrook-workspace --lib specs::`. Template files: `cargo test -p sendrook-workspace --lib templates::`. `cargo test -p sendrook-workspace` (layout, slugs, byte-identical re-save, proptest round-trip incl. variables/headers/environments, permissions, rename chain, `save_faults`; `--test examples --test descriptions --test local_state --test vars --test secrets_auth --test scripts_store` (scripts and assertion rows, format 5/6); MQTT/SOAP format 10: `--test acceptance_extra format_mqtt_soap::`; plugin auth format 11: `--test secrets_auth plugin_auth::`).
