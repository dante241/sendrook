# sendrook-workspace

Pure-model tree (`sendrook_model::Workspace`) ⇄ YAML files. Entry points: `create`, `open`, `save`, `read_request_file`, `read_local` / `write_local`, `write_example_body`, `example_rel_paths`; result of open/create is `Opened { workspace, file_index, read_only, warnings }`.

## Layout
`MANIFEST` (`sendrook.yaml`: id, name, format_version, settings, collection `order`) · `COLLECTIONS`/`<slug>/COLLECTION_META` · folder dir + `FOLDER_META` · `<slug>` + `REQ_EXT` · examples `<req-stem>.<name-slug>` + `EXAMPLE_EXT` with the body sidecar `BODY_EXT` next to their request. `order:` lists child **slugs**. `ensure_gitignore` adds `GITIGNORE_LINE` (`.sendrook/`); `.sendrook/local.yaml` (`LocalState`) holds per-checkout UI state.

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
- `Workspace.examples: BTreeMap<Id, Example>`; `Request`, `Folder`, `Collection` carry `description` (Markdown, plain string field in their YAML).
- `CURRENT_FORMAT_VERSION` = 2 (highest read/written), `CREATE_FORMAT_VERSION` = 1 (new workspaces). `save` raises the manifest to `EXAMPLE_FORMAT_VERSION` (2) as soon as the workspace has an example, and never lowers it (`FileIndex` remembers the version read). A build that only knows v1 opens such a workspace read-only (`workspace.format_too_new`) instead of dropping example files on save.

## How it works
- **Open:** `Loader::items` reads children listed in `order`, then extra files sorted by name; `Loader::claim` keeps the first file per id. `Loader::children` notes `*.example.yaml` files; `Loader::examples` loads them last: an example whose request is not in the tree is an orphan (`workspace.example_orphan`, left on disk, not owned); a missing sidecar → `workspace.example_asset_missing` (example still loads). Other warnings: `workspace.order_missing_file`, `workspace.duplicate_id`, `workspace.format_too_new` (args `found`, `supported`).
- **Save:** `Plan::node` walks the tree, `Plan::examples` places example YAML next to the request's (new) file (`example_fits` keeps the old name, `example_fresh` adds `-2`, `-3`…), `Plan::assign` gives slugs only to items without a known path (`slug.rs`). Order inside `save`: moves (requests, containers and example bodies; never onto a path another pending item still owns; a cycle steps one source `aside` to `.tmp-<id>…`, a name `open` still loads) → delete files of removed items and bodies of removed examples (only paths in `FileIndex`) → `write_if_changed` (temp file in same dir → fsync → rename) → remove empty dirs.
- `FileIndex`: id → file (`path(id)`), file → fingerprint (`changed_on_disk` tells the engine someone else wrote since), example id → owned body file, and the manifest version.
- Example writes go body first: the engine calls `write_example_body` at `example_rel_paths(..).1`, then `save`s the YAML; a failed YAML save removes the body.

## Want to change X → touch
| Want | Change |
|---|---|
| New persisted field | add to the model struct (keep `#[serde(flatten)] extra`); `NodeFile`/`ManifestFile` only for container meta |
| New file kind / layout change | constants at top of `lib.rs`, `Plan::node`, `Loader::children`, `aside`; bump `CURRENT_FORMAT_VERSION` and raise the manifest version only when the workspace uses the feature (see `EXAMPLE_FORMAT_VERSION`) |
| New example field | `Example` / `ExampleResponse` in `crates/model/src/example.rs` → engine `example_save` / `summary` |
| New warning | build a `Diagnostic` with a stable code + args → `WARNING_CODES` + `errors.ftl` (see [i18n.md](i18n.md)) |

## Traps
- A rename cycle interrupted mid-save leaves a `.tmp-<id>` file/dir; `open` loads it and the next save renames it home.
- A blocked source whose path differs from another item's new path only by case is not deleted on Linux (avoids deleting the fresh file on macOS); next open warns `workspace.duplicate_id`.
- `save` refuses (`workspace.format_too_new`) before touching disk when the manifest is from a newer version.
- Only the sidecar next to the example YAML is owned: a hand-edited `body.path` pointing elsewhere is never moved or deleted (the engine also refuses to read it outside the root).

## Verify
`cargo test -p sendrook-workspace` (layout, slugs, byte-identical re-save, proptest round-trip, permissions, rename chain; `--test examples --test descriptions --test local_state` ran green).
