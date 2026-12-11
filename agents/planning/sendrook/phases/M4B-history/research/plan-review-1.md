**Verdict: NEEDS-FIX.** Coverage holds up: every UC has at least one AC, every AC has a task, no task lacks a UC/AC, all AR quotes match ARCHITECTURE word for word, the graph has no cycles, and `phase_gate.py --check plan` exited 0. The P1 and P2 items below need fixing before code starts.

1. **P1, no way to view a history response without creating a draft.** AC-16.d (CONTEXT:165) needs the History pane's Response mode to show the stored response in the viewer. The only API that loads one into a viewer is `history_open` (CONTEXT:212/214), which also creates a draft. `history_get` returns no body. Add `history_view(view_id, id) -> Option<ResponseView>`, like `example_open`, to the Engine and IPC contracts and to T4/T6/T12. Two related slips: the `view_id` for `history_open` is never defined, and T12 (PLAN:82) says "tab mới id = draft.id", but `tabs.ts:76` uses `id: newTabId()` plus `requestId`. It should read `requestId = draft.id`.
2. **P1, tests can't wait for the background write.** D11 and AC-03 make the write fire-and-forget. The count and "0 bản ghi" clauses (AC-02.a–h, AC-06, AC-09.c) and the byte scan in AC-04.a (CONTEXT:78) all race it; AC-04.a can pass without testing anything. Add a test-visible way to wait for pending writes, such as `history_idle().await`. AC-03.b (:76) also needs a contract for adding a warning to a console entry that is already finished.
3. **P1, no working way to inject faults.**
   - AC-03 (:75–77) relies on `chmod 0444`. That does nothing to a connection that is already open in WAL mode. Doing it before open just disables history, so there is no `write_failed` and AC-03.c can't recover. Root CI ignores it anyway.
   - AC-12.f (:134) asks for a fault "after the check step" inside a single `move_data_dir` call, and nothing in the contract allows that.
   - Fix: add a test hook for the store and the filesystem in the T3/T5 contracts, like `Engine::with_trash`.
4. **P2, T3 verify misses the tests it affects.** Once `data_dir` is `Some`, the DB also opens in `app_prefs`, `trash`, `workspaces`, `secrets_send`, `acceptance_m3b/cookies` and `acceptance_m4r/common`. Some of these assert directory listings (`settings.rs:219`, `trash.rs:316`, `workspaces.rs:347`), and on Windows a tempdir can't be deleted while a connection is open. T3's verify (PLAN:31) runs none of them.
5. **P2, the leak-test premise is false (CONTEXT:311, PLAN:34).** `secrets.rs:460` (ac03_a) never sends a request. `secrets_send` ac03_a sends with the secret store unavailable, so the wire keeps `{{token}}`. Both pass trivially for history, so AC-04 in T0 is the only real leak proof.
6. **P2, missed `response_diff` callers.**
   - `crates/engine/tests/perf_transform.rs` is not in T4's `[file:]`.
   - `app/src-tauri/tests/acceptance_m2/{contract,examples,transform}.rs` call `response_diff` without `part` (`transform.rs:169`). They are not in T6's `[file:]`, and T6 verify doesn't build with `--features acceptance`, so they only go red at TZ.
   - Fix: either make `part` default to body, or add these files and `--test acceptance_m2` to T6.
7. **P2, T4 needs files it doesn't own.** Sending an unsaved draft so its variables resolve from the parent (AC-09.c) goes through `send.rs::run` → `chain::plan` / `interpolate`, which look requests up by tree id (`send.rs:576` only covers saved ids). T4 doesn't list `send.rs`, `chain.rs` or `vars.rs`, and D30 gives `send.rs` only to T3. Add T3 → T4 for `send.rs` and list the other two; the contract also never says where a draft stores its parent.
8. **P2, values produced with no consumer.**
   - `history_error()` (`history.too_new` / `unavailable`) never reaches AppInfo, IPC or the UI. What `history_*` does while history is off is unspecified.
   - `data_dir_warning` has no UI clause.
   - `history.masked_fields` in `HistoryOpened` / `SavedAs` warnings has no UI clause in T12 or AC-16.
   - `DataDirMoved.warnings` is lost because T11 restarts right away.
9. **P2, window between the data dir move and restart.** D19/T5 say "dời không đổi engine đang chạy", but the store is closed and the old `cookies/` folder deleted. `cookies.rs:136–151` writes the old `<data_dir>/cookies` on every cookie change, which recreates it and leaves the new folder without those cookies. Sends in that window go unrecorded. Either block persistence after the move or do the move at the next startup (easier to test).
10. **P2, D21 (CONTEXT:282) has no API.** "Nút disabled khi không có cửa sổ chính" needs a query and a clause, but T6 (PLAN:50) returns `Ok(())` silently.
11. **P3, missing clauses.**
    - AC-02.f (:72) does not cover `PromptRequired`.
    - AC-05.d (:88) leaves out Form.
    - AC-07 has nothing for a header-line match, the 64 KiB cut-off, or `limit` 0→50 / >200→200.
    - AC-16.c (:164) leaves out the redacted note.
    - AC-10 has nothing for duplicate names.
    - The AC table's "Task nguồn" is missing T12 on AC-15, T10 on AC-16, T1 on AC-06 and T5 on AC-08.
12. **P3, visual checks done by reading CSS.** AC-15.d (:153, 44 px via token/constant) and AC-17.d (:175, class uses `--err-soft`) read tokens and classes. They should be measured by fidelity regions.
13. **P3, gates that don't measure what they claim.** `perf_response.rs` has no `data_dir`, so AC-23.b never exercises history. The AC-23.c `$TMPDIR` count is only in prose; it isn't in TZ's `[verify:]` (PLAN:90).
14. **P3, smaller gaps.**
    - T9's default for Mod+Y lives in `shortcuts.ts` DEFAULTS and `CheatSheet.svelte`, neither of which is in its `[file:]`. On Windows/Linux, Ctrl+Y is redo.
    - `HistorySettings` has no `extra` field (AR-12; `user.rs:42` has one), so unknown `history.*` keys get dropped.
    - The fixture row "Authorization: Bearer ***" (D47 data, :222) contradicts D14's full mask (`Authorization: ***`), and with that mask `Me` wouldn't match "token". Record it as a deliberate deviation.
    - T5 (path checks plus recursive delete) should also list the `senior-security` skill.