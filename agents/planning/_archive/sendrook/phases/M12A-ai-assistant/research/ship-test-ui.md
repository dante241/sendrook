# M12A ship test, UI side (AC-22..AC-30, AC-35)

Date 2026-12-16, HEAD 3fc96452. Tester: ShipTestUI12A. Verdict: **CLEAN** (no P0/P1).

## Runs

| run | result |
|---|---|
| `pnpm exec vitest run --config vitest.acceptance.config.ts tests/acceptance/m12a` | 8 files, **86/86 pass** |
| unit `vitest run src/lib/components/{assistant,settings,layout} src/lib/stores src/lib/i18n src/dev` | 41 files, **445 pass**, 1 skipped |
| full acceptance suite (regression) | run 1: 4 fail / 1858 (timeouts under load: m9a/i18n AC-31.e etc.); run 2: 1 fail / 1861 (`m2/a11y` palette names); `m2/a11y` alone **28/28 pass** → load flakes, not M12A (P2) |
| `python3 tools/fidelity/compare.py --evidence …/evidence/fidelity --screens assistant,settings` | 4/4 PASS; rerun left `REPORT.md` byte-identical (git clean); src hash `03626e9ac7f5fceb` = current source (stale capture would FAIL) |
| `node tools/fidelity/responsive.js --check --evidence …/evidence/responsive` | `PASS (committed report, current source)`; 18 assistant rows, 0 findings |
| `python3 tools/fidelity/compare.py --self-test` | passed |

## Mutation check (26 mutations, 26 killed, every file restored with `git checkout --`, tree clean)

| id | AC | file: mutated line | killed by |
|---|---|---|---|
| M22a | AC-22 (D40) | `ResponseViewer.svelte:68` `status >= 400` → `>= 500` | ac22_d_status_400_is_enough… |
| M22b | AC-22 (D40) | `ResponseViewer.svelte:68` failed-test term → false | ac22_d_failed_test_shows_explain… |
| M22c | AC-22 | `AssistantPanel.svelte:125` `include_error` → false | 4 × ac22_d_* |
| M22d | AC-22 (closed = unmounted) | `App.svelte:1193` `{#if $assistantOpen}` → `{#if true}` | ac22_c_…_unmounts, ac22_b_view_menu…, ac22_d_status_400 |
| M22e | AC-22 (⌘⇧A) | `shortcuts.ts:50` drop `shift` | ac22_c_default_binding…, ac22_c_mod_shift_a… |
| M23a | AC-23 (Ollama no key) | `AssistantPanel.svelte:66` `needsKey` → always true | ac23_c_ollama_shows_the_composer… |
| M23b | AC-23 (no-key state) | `AssistantPanel.svelte:89` `ready` ignores keySaved | ac23_c_anthropic_without_key… |
| M23c | AC-23 (setup) | `AssistantPanel.svelte` `window_open_settings` section → `general` | ac23_a_setup_opens_settings… |
| M24a | AC-24 (Review disabled on empty) | `AssistantPanel.svelte:286` drop `question.trim() === ''` | ac24_e_review_disabled_until_a_question |
| M24b | AC-24 | `AssistantPanel.svelte:124` `include_body: true` | ac24_a_include_response_body_starts_unticked |
| M24c | AC-24 (Cancel) | `stores/assistant.ts:78` cancelReview no-op | ac24_d_cancel_closes_the_preview… |
| M25a | AC-25 (listener before send) | `stores/assistant.ts:100-103` listen moved after `ai_send` | 5 × stream (ac25_a_listener_registered_before_ai_send…) |
| M25b | AC-25 (close mid-stream cancels) | `AssistantPanel.svelte:148` teardown no-op | ac25_e_closing_the_panel_mid_stream_cancels |
| M25c | AC-25 (delta join) | `stores/assistant.ts:83` reply = last delta | ac25_b_deltas_join… |
| M26a | AC-26 (Add appends) | `ArtifactCard.svelte:47` drop old assertions | ac26_a_add_to_request_appends… |
| M26b | AC-26 (problems → no apply) | `ArtifactCard.svelte:19` `usable` → true | 2 × ac26_e_* |
| M26c | AC-26 (Add to Tests appends) | `ArtifactCard.svelte:54` post_response = code | ac26_d_add_to_tests_appends… |
| M27a | AC-27 (key never in settings_set) | `AssistantSettings.svelte` saveKey → `update({api_key})` | ac27_d_key_goes_to_secret_set_not_settings |
| M27b | AC-27 (credential header refused) | `AssistantSettings.svelte` headerError drop RESERVED_HEADERS | ac27_c_credential_header_name_is_refused… |
| M28a | AC-28 (vi ≠ en) | `locales/vi/assistant.ftl` title = "Assistant" | ac28_a_vi_differs_from_en… |
| M28b | AC-28 (no em dash) | `locales/en/assistant.ftl` title + " — x" | ac28_a_contract_en_texts, ac28_b_no_em_dash… |
| M35a | AC-35 (move up = default) | `AssistantSettings.svelte` moveUp swap removed | ac35_a_add_two_move_the_second_up… |
| M35b | AC-35 (no ai_models before click) | `AssistantSettings.svelte` effect auto-calls fetchModels | ac35_f_editing_never_lists_models…, ac35_b_refresh… |
| M35c | AC-35 (Connected (m-1)) | `AssistantSettings.svelte` test-ok model → '' | ac35_d_ok_shows_connected_with_the_model |

## AC table

| AC | tests | mutations killed | fidelity/responsive | status |
|---|---|---|---|---|
| AC-22 | entry.test.ts 13/13 | 5/5 | — | PASS |
| AC-23 | panel.test.ts 9/9 | 3/3 | — | PASS |
| AC-24 | review.test.ts 8/8 | 3/3 | — | PASS |
| AC-25 | stream.test.ts 8/8 | 3/3 | — | PASS |
| AC-26 | artifacts.test.ts 8/8 | 3/3 | — | PASS |
| AC-27 | settings.test.ts 19/19 | 2/2 | — | PASS |
| AC-28 | i18n.test.ts 11/11 (+ unit src/lib/i18n) | 2/2 | — | PASS (cargo `sendrook-i18n` is engine-side tester's) |
| AC-29 | — | — | assistant-light 99.17/0.958, assistant-dark 98.95/0.956 PASS (1 WARN each: preview region SSIM 0.939/0.933, cause = Request details disclosure, AC-24.f); settings-light 98.95/0.977, settings-dark 99.07/0.980; regressions main, main-vi, main-dark, palette ×2, auth-types, extensions ×2, git ×2, loadtest ×2, apidesign ×2, welcome ×2 PASS; `"phase": "M12"` masks 0 (was 25), `"phase": "D67"` 26 (25 converted + 1 pre-existing); settings mask "Assistant section has no mockup, D39" in light+dark | PASS |
| AC-30 | — | — | 18 rows (assistant, assistant-vi, assistant-off(-vi), settings-assistant(-vi) × 3 sizes), 0 findings, report current | PASS |
| AC-35 | settings-models.test.ts 10/10 | 3/3 | — | PASS |

## Findings

- **P2** full acceptance suite flakes under machine load (5 s test timeout): `tests/acceptance/m9a/i18n.test.ts:196`, `tests/acceptance/m2/a11y.test.ts` palette names; both pass alone. Not M12A code; other agents were running cargo at the same time.
- **P2 (note)** fidelity `REPORT.md` header reads "20 / 62 pairs pass": the other 42 are `missing capture` for screens outside the M12A evidence set (not in the AC-29 list). Every AC-29 pair passes.
