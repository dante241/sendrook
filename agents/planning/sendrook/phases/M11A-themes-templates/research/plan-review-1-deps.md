**VERDICT: NEEDS-FIX.** I found 2 P1 and 3 P2 dependency issues, plus 3 smaller ones. T0a, T0b and TZ are all present, TZ depends on all 16 other tasks and carries AC-01 to AC-31, and no code task has `[skill: —]`.

**P1, T7 cannot pass its own verify after only T1.** Decision D28 leaves `Engine::effective_mode()`, `active_theme()`, `themes()` and `subscribe_templates()` as `todo!()`. T7 calls all four:
- `apply_shell` runs inside `build_app` setup (`app/src-tauri/src/lib.rs:452`), so every app test hits it.
- `app_info` reads `AppInfo.color_theme`.
- `settings_set` emits `themes://changed`.
- `forward_workspace_events` runs on every workspace bind (`windows.rs:499/1259/1407/…`).

So `contract`, `windows`, `run_ipc git_ipc::` and `acceptance_m2` panic until T4 and T5 merge.
- **Fix:** add `subscribe_templates` to the D28 real-body list (T1 already owns `template_events`).
- **Fix:** split T7. T7a covers `.typ`, command signatures, `build.rs`, capabilities, `bindings.ts` and `fixture-data.ts`, depends on T1, and feeds T8/T10. T7b covers `apply_shell`, native theme, `windows.rs`, the forwarding, the menu and the `extensions_ipc` red test, and depends on T7a, T4 and T5.
- **Fix:** recompute the `tầng:` line after the split.

**P1, T6 and T5 depend on each other in two ways.**
- T6's AC-17.a test calls `subscribe_templates()`, which stays `todo!()` (in T5's file) until T5. The same fix as above, or `T6 [depends: T1,T5]`.
- AC-17.b–d ("no second event from the watcher within 2.5 s") is tested in T5's `templates_api`, but the dedupe lives in T6's watcher. Before T6 the old watcher sends a reload, not `TemplatesChanged`, so the clause passes without testing anything. Move those assertions into `templates_watch.rs` and give T6 `[depends: T1,T5]`. T6 is off the critical path and T14 stays in layer 5.

**P2, T0a and T7 overlap.** T7's `[file:]` includes `app/src-tauri/tests/`, which is a prefix of T0a's `app/src-tauri/tests/acceptance_m5a/m11a/`.
- `engine_ready` won't dispatch them together, so the claimed layer-2 width of 5 is really 4.
- T7's pin-grep `acceptance_m5a/*/ipc.rs` also matches T0a's `m11a/ipc.rs`.
- **Fix:** list T7's test files one by one and exclude `m11a/`.
- **Fix:** correct the ownership line `app/src-tauri/** chỉ T7`; T1 and T0a also write there.

**P2, T13 is missing T4.** T4 edits `app/ui/src/lib/styles/contrast.test.ts`. `compare.py` hashes all of `app/ui/src` and `locales` (`HASH_PATHS`), and T4 is not upstream of T13. If T4 lands or is rerouted after capture, every pair fails as "stale capture". Add T4 to T13's `[depends:]`.

**P2, T10 is missing T8 and T0b.**
- T10 listens on `THEMES_CHANGED`, which T8 defines in `window-look.ts`, but T10 depends only on T7. Add T8; T10 moves to layer 4 and the critical path doesn't change.
- Unlike T9 and T11, T10 neither depends on T0b nor runs `tests/acceptance/m11a/settings-theme.test.ts` (AC-22). Add both.
- No task before TZ runs `m11a/i18n.test.ts` (AC-28). Add it to T11's verify.

**P3**
- **T4:** "refresh the cache after a settings change" touches the settings path (`crates/engine/src/settings.rs`, `set_user_settings_checked`). That file is in no task's `[file:]`. Either say the cache is keyed by the `color_theme` id inside `themes.rs`, or add `settings.rs` to T4.
- **T14:** it documents T3/T4 (theme file format, built-ins, registry), but T4 is not upstream of it. Add T4; T8 is already covered through T11.
- **`templates_support.rs`:** it is shared by T5 and T6 but only T1 owns it. State that it is frozen after T1, or name one task as its owner.

These checks came back clean:
- Every verify target and feature named in the plan exists (`workspace_fs`, `watch`, `layering`, `i18n_codes`, `runner`, `run_ipc`, `acceptance_*`, the `fixture`/`acceptance`/`specta` features, `test:acceptance`).
- `.ftl` files are loaded by glob, so the new `extensions.ftl` needs no registration.
- `tests/acceptance` is excluded from `pnpm check`, so T0b running early can't break other tasks' checks.

VERDICT: NEEDS-FIX