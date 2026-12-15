# M9B ship review: tester lens

Range `61b63245..HEAD` (HEAD `65b6ccfa`). Gate env: `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_BUILD_DIR=$PWD/target/build-dir`.

## Findings

| Sev | Count |
|---|---|
| P1 | 0 |
| P2 | 1 |
| P3 | 1 |

### P2-1: AC-03.b "most literal template wins" is not exercised (mutant M02 survives)
- Evidence: `crates/spec/src/mock/table.rs` `MockTable::route`, operation loop `if best.is_none_or(|(s, _)| score > s)`. Changing `>` to `<` (fewer literals win) leaves `mock::table::` and the engine `m9b::` suites green.
- Why it survives: `table/tests.rs::ac03_b_most_literal_template_wins` and `m9b::route::ac03_b_users_me_beats_users_id_without_x_tenant` send `GET /v1/users/me` **without** `x-tenant`. `getUser` (`/users/{id}`) requires `X-Tenant`, so it is never a candidate, and `/users/me` wins with no competition. The literal-count ordering is not tested on this route.
- AC: AC-03.b, D2.
- Fix: in `ac03_b_most_literal_template_wins`, also assert `req("GET", "/v1/users/me", &[], &[("x-tenant", "a")])` → `"GET /users/me"`. With the header both templates match, and only literal count decides the winner.

### P3-1: D17 per-workspace port numbering is not pinned (mutant M14 survives)
- Evidence: `crates/engine/src/mock/saved.rs` `Engine::mock_server_create`, `let taken = |p| s.mock_servers.iter().any(|m| mine(m) && m.port == p)`. Dropping `mine(m) &&` (ports counted across all workspaces) leaves the `m9b::` and `runner mock_` tests green.
- AC: D17 says "4010 + n nhỏ nhất chưa dùng bởi mock đã lưu **của workspace**". AC-18.a–c check 4010/4011 only inside A and check `B mock_servers() == []`. B never creates a mock.
- Fix: in `m9b::saved::ac18_c_*` (or a new `ac18_b` row), after A holds 4010, have B call `mock_server_create("specs/users.yaml")` and assert `port == 4010`.

## AC → named test, re-run results (all pass)

| AC | Tests (re-run by me) | Result |
|---|---|---|
| AC-01 | `m3_model` `m9b::ac01_a..e_*` (11), `codes_m4c` `m9b::ac01_f_mock_codes_listed_and_translated_in_en_and_vi` (3 incl. helpers' cases) | 11 + 3 ok |
| AC-02 | `sendrook-spec --lib mock::route::` (8), `sendrook-engine --test assertions` (43) | ok |
| AC-03..05 | `mock::table::tests::ac03_*/ac04_*/ac05_*`; engine `m9b::route::ac03_* (6) / ac04_* (4) / ac05_* (5)` | ok |
| AC-06..08 | `mock::respond::`, `mock::prefer::`; engine `m9b::respond::ac06_* (9) / ac07_* (7) / ac08_* (4)`; `sendrook-import --test openapi resolver_` (4) | ok |
| AC-09..12 | engine `m9b::respond::ac09_* (3)`, `m9b::serve::ac10_* (5) / ac11_* (5) / ac12_* (1)`; `runner mock_serve::` | ok |
| AC-13..15 | engine `m9b::live::ac13_* (4) / ac14_* (4) / ac15_* (5)`; `runner mock_live::` | ok |
| AC-16..17 | engine `m9b::reload::ac16_* (6) / ac17_* (2)`; `runner mock_reload::` | ok |
| AC-18 | engine `m9b::saved::ac18_* (7)`; `runner mock_saved::` | ok |
| AC-19..20 | engine `m9b::examples::ac19_* (7)`, `m9b::demo::ac20_* (2)`; `runner mock_examples::` | ok |
| AC-21..23 | cli `m9b::mock::ac21_* (4) / ac22_* (7) / ac23_* (3)`; `run_cli mock` (14); `--test no_hardcoded` (2) | ok |
| AC-24..25 | app `m9b::ipc::ac24_* (6)`, `m9b::events::ac25_* (4)`; `run_ipc mock_ipc::` (9), `spec_ipc::` (8); `--test contract` (58); `--test bindings` (16) | ok |
| AC-26..31 | vitest `mock.test.ts`, `mock-bar.test.ts`, `apidesign-shell.test.ts`, `mock-traffic.test.ts` (`ac26_*`..`ac31_*`: 37/29/31/17/14/13 named cases); `test:acceptance tests/acceptance/m9b` 35/35 | ok |
| AC-32 | `vitest run src/dev` (in the 262 pass / 1 skip run; the skip is `fixture.test.ts` "a listed screen without a module…", which skips when every screen is built); gate `17-fidelity.log` 9/9 PASS | ok |
| AC-33 | `vitest run src/lib/styles/contrast.test.ts` (same run); gate `18-responsive.log` PASS, `19-responsive-mock-screens` pass | ok |
| AC-34 | gate `last.json`: 34/34 pass. I re-ran only the scoped targets above, not the whole gate | ok |

Rust totals: engine `m9b::` 86, cli `m9b::` 14, app `m9b::` 10, spec `mock::` 52, runner `mock_` 48. All passed.

## Mutation run (one mutant at a time; each file restored with `git checkout -- <file>` and checked `git diff --quiet -- <file>`: all clean)

| # | Area | Mutation | Verdict | Killed by |
|---|---|---|---|---|
| M01 | route precedence (tie) | ops `score > s` → `>=` | killed | `table::ac03_d_tie_goes_to_the_operation_declared_first` |
| M02 | route precedence (literals) | ops `score > s` → `<` | **SURVIVED** | (P2-1) |
| M03 | example precedence | example score drops constraint count | killed | `table::ac05_d_more_constraints_win_then_list_order` |
| M04 | 405 | `Allow` joined by `","` | killed | `table::ac04_b_*` |
| M05 | 405 | example methods not added to `Allow` | killed | `table::ac04_b_allow_counts_example_methods_ignoring_their_constraints` |
| M06 | `Prefer` code fallback | drop `NXX` key | killed | `m9b::respond::ac07_h_prefer_table_rows` |
| M07 | `Prefer` code | status sent 200 instead of NNN | killed | `prefer::ac07_a/b/e/h` |
| M08 | error-injection seed | `with_seed` → `Rng::new()` | killed | `m9b::live::ac13_c_same_seed_same_status_sequence` |
| M09 | latency | `delay_ms = 0` | killed | `m9b::live::ac13_a_*`, `m9b::respond::ac08_c_*` |
| M10 | traffic ring cap | cap at 201 | killed | `m9b::live::ac15_c_ring_keeps_the_last_200` |
| M11 | query masking | key compare case-sensitive | killed | `m9b::live::ac15_d_*` |
| M12 | query masking | masking removed | killed | `m9b::live::ac15_d_*` |
| M13 | D37 generated skip | `&& !generated(e)` removed | killed | `m9b::demo::ac20_a/b`, `m9b::examples::ac19_a/b/d` |
| M14 | saved port allocation | ports counted across workspaces | **SURVIVED** | (P3-1) |
| M15 | saved port allocation | start at 4011 | killed | `m9b::saved::ac18_a/b` |
| M16 | reload on own write | `mock_spec_saved` call removed (`spec.rs`) | killed | `m9b::reload::ac16_b_spec_save_of_the_app_reloads_too` |
| M17 | reload on own write | `mock_workspace_written` call removed (`ops.rs`) | killed | `m9b::reload::ac16_e_*` |
| M18 | `watch.rs` seed | `reported` starts empty | killed | `--test watch` `spec::spec_left_as_it_was_at_start_raises_no_spec_changed` |
| M19 | CLI exit code 2 | `EXIT_START = 1` | killed | cli `m9b::mock::ac22_d/ac22_e` |
| M20 | traffic hidden when stopped | `{#if $openMock?.info}` → `{#if $openMock}` | killed | `apidesign-shell.test.ts` `ac30_e_traffic_shows_under_problems_only_when_the_open_spec_has_a_running_mock` |

Score: 18/20 killed. Survivors: M02 (P2-1) and M14 (P3-1).

Tree note: other sessions edited files during this review (`AGENTS.md`, `CHANGELOG.md`, `docs/knowledge/**`, `crates/engine/tests/runner/main.rs`, `crates/engine/tests/runner/zz_probe.rs`, `.omp/rules/rust-tests.md`, other `research/*.md`). This lens wrote none of them; it added only this report.
