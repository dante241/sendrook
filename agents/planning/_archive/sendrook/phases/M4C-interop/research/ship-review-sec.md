I found no P0, P1 or P2 issues in `56dadc4..fabfde0`: no panics, unbounded recursion or allocation, path traversal, secret-store leak or missing export masking. There are five P3 findings, listed below. This was a read-only code review; I didn't run any tests.

**Findings**

- **P3 · `crates/engine/src/import/walk.rs:301-315` (`read_file`) · D31 / AC-07.q.** A file can be swapped between listing and opening. Files are typed with `file_type()`, but then opened by path with `File::open(path)`, which follows links and blocks on a FIFO. If someone replaces a listed file with a FIFO before it is opened, the preview hangs on that blocking-pool thread. D31 says preview "never calls `File::open` so never hangs", which only holds when nothing changes the folder in between. Separately, each read is capped at `FILE_LIMIT + 1`, not at the remaining batch budget. If files grow after the metadata check, one batch can read up to 200 × 50 MB. Fix: on unix, open with `custom_flags(O_NOFOLLOW | O_NONBLOCK)` and check `file.metadata()?.is_file()` on the open handle. Pass the remaining 200 MB budget into `read_file`.
- **P3 · `walk.rs:177-194` (`Walk::bruno`) and `walk.rs:282-291` (`bruno_collection`) · AC-02 / D15 / D32.** Inside a Bruno folder, every regular file is counted toward the 200-file cap and read into memory. That includes non-`.bru` files and paths listed in `ignore`. `parse_collection` only drops ignored paths after reading them (`bruno.rs:72`). Consequences:
  - One 60 MB `assets/demo.mp4` makes the whole collection fail with `import.too_large`, instead of producing the `not_bru` warning.
  - An ignored `dist/` with more than 200 files fails the whole batch with `import.too_many_files`.
  - Up to 200 MB of files that are never used gets read.

  Fix: read `bruno.json` first and apply `ignore` during the walk. List non-`.bru` files without reading them, and pass them to `parse_collection` as names only.
- **P3 · `crates/import/src/bruno/map.rs:418-424, 433-447` (`file_path` / `part`, `body:file`) · AR-83, Postman parity.** Paths from `@file(/Users/x/.ssh/id_rsa)` or `@file(../../secret)` are imported without the `import.file_outside_workspace` warning that `postman.rs:396-410` (`check_path`) gives. Sending is still blocked by `check_files` (`send.rs:832`), unless the user has turned on `allow_outside_workspace`. With that setting on, an untrusted `.bru` silently uploads a local file to its URL. Fix: run the same absolute-path / `..` check (move `check_path` into a shared helper).
- **P3 · `crates/import/src/export/har.rs:115` and `crates/import/src/export/openapi.rs:383-386` · AR-83.** The password in a URL's userinfo is exported in clear text. HAR copies `r.url` (e.g. `https://ann:hunter2@api.test/x`) into `request.url`. OpenAPI's `Base::Origin` slices `scheme://user:pass@host` into `servers[].url`. History already masks this (`history_mask.rs:74`), and `lit::mask_proxy_password` does exactly this masking (`user:***@host`). The Postman exporter has the same leak and it predates this diff, so this is a gap in the new code paths, not a new pattern. Fix: apply that masking to the URL / origin and add `export.credential_masked`.
- **P3 · `app/src-tauri/src/commands/import.rs:11-20` (`import_preview_paths`) · AR-84.** This now accepts any directory path from the WebView. The engine walks it and returns relative file names through `import.file_skipped` warnings and `ImportSource.name`, so a compromised WebView can list any directory (e.g. `~/.ssh`). The old `import_preview_file` could only test one path at a time. This is defence in depth only; CSP and the capability list are unchanged and grant no `fs:` or `shell:` permission. Fix, if you want it: only accept paths the backend has seen from the drag-drop event or the dialog plugin.

**Areas I checked and found clean**

- **Bruno parser:** `block.rs` slicing is on ASCII boundaries, an unclosed block returns `import.bru_syntax` instead of panicking, and folder names end up as `slugify` file names, so no traversal.
- **HAR import:** the hand-written base64 decoder can't panic, and `host_and_path` slices safely.
- **Swagger 2:** `$ref` resolution is single-level with no loop, nothing external is fetched, and nesting depth is limited by serde_json (128) and the existing YAML decoder.
- **Folder walk:** symlinks and FIFOs inside folders are skipped unopened, the input path is followed once, both caps are checked before any read, and a too-large batch keeps the previous pending batch.
- **Masking on import:** D36 masks `Set-Cookie` in HAR examples at preview, for both paste and paths.
- **Secret store on import:** only the secrets of the picked scopes are written (the `ClientCert`/`Proxy` scopes are never produced by any importer). Bruno `vars:secret` values import empty, and `secret_names` excludes them.
- **Export masking:**
  - Literal Bearer / ApiKey (header and query) become `***`; Basic always becomes `Basic ***`.
  - Cookie / Set-Cookie and collection and folder headers are masked, including headers inherited by a folder export.
  - Secret variables get `default: ""`.
  - OAuth2, JWT and SigV4 secrets are left out.
- **UI:** the drop handler ignores empty path lists, and the only `{@html}` (`MarkdownView`) goes through DOMPurify.
- **CLI:** `secret_options` is shared with `send`, and `--dry-run` writes nothing.

**Verdict:** correct, confidence 0.8. All five findings are hardening (a concurrent-change race, wasted reads, warning parity, the userinfo password, IPC exposure), not merge blockers.