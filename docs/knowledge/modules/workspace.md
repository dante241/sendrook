# sendrook-workspace

Pure-model tree (`sendrook_model::Workspace`) ⇄ YAML files. Entry points: `create`, `open`, `save`, `read_request_file`; result of open/create is `Opened { workspace, file_index, read_only, warnings }`.

## Layout
`MANIFEST` (`sendrook.yaml`: id, name, format_version, settings, collection `order`) · `COLLECTIONS`/`<slug>/COLLECTION_META` · folder dir + `FOLDER_META` · `<slug>` + `REQ_EXT`. `order:` lists child **slugs**. `ensure_gitignore` adds `GITIGNORE_LINE` (`.sendrook/`).

## How it works
- **Open:** `Loader::items` reads children listed in `order`, then extra files sorted by name; `Loader::claim` keeps the first file per id. Warnings are `Diagnostic` codes `workspace.order_missing_file`, `workspace.duplicate_id`, `workspace.format_too_new` (args `found`, `supported`).
- **Save:** `Plan::node` walks the tree; `Plan::assign` gives slugs only to items without a known path (`slug.rs`: deunicode → `[a-z0-9-]`, `untitled`, Windows reserved names suffixed, case-insensitive uniqueness, folder and request share a namespace). Order inside `save`: moves (never onto a path another pending item still owns; retried pass by pass) → delete files of removed items (only paths in `FileIndex`) → `write_if_changed` (temp file in same dir → fsync → rename; keeps existing permissions, new files follow umask) → delete leftover blocked sources → remove empty dirs.
- `FileIndex::path(id)` = file of an item relative to the root (used by the engine to check a file belongs to the workspace).

## Want to change X → touch
| Want | Change |
|---|---|
| New persisted field | add to the model struct (keep `#[serde(flatten)] extra`); `NodeFile`/`ManifestFile` only for container meta |
| New file kind / layout change | constants at top of `lib.rs`, `Plan::node`, `Loader::children`; bump `CURRENT_FORMAT_VERSION` + migration |
| New warning | build a `Diagnostic` with a stable code + args (i18n) |

## Traps
- Swapping two names (a cycle) is written fresh, not renamed: a crash between the two writes can lose one file's content.
- A blocked source whose path differs from another item's new path only by case is not deleted on Linux (avoids deleting the fresh file on macOS); next open warns `workspace.duplicate_id`.
- `save` refuses (`workspace.format_too_new`) before touching disk when the manifest is from a newer version.

## Verify
`cargo test -p sendrook-workspace` (layout, slugs, byte-identical re-save, proptest round-trip, permissions, rename chain).
