# M12A ship test — engine + app (mutation check)

Tester: ShipTestEngine12A · 2026-12-16 · HEAD `3fc96452` · runner: `/tmp/st12a/mut.sh` (perl literal substitution → targeted cargo suites → `git checkout -- <file>` → `git diff --quiet` per file; all 122 runs ended `clean`; tree verified clean for `crates/` + `app/` at end).
Stopped early on Main's order: M21e–h, M31a–b, M33a–h, M34a–f were **not run** (M21e was interrupted mid-build, discarded, `windows.rs` restored).

## Baseline (all green)

| Suite | Result line |
|---|---|
| `cargo test -p sendrook-model --lib ai::` | ok. 14 passed; 0 failed |
| `cargo test -p sendrook-engine --features acceptance --lib ai::` | ok. 51 passed; 0 failed |
| `cargo test -p sendrook-engine --features acceptance --test runner ai_` | ok. 94 passed; 0 failed |
| `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12a::` | ok. 92 passed; 0 failed |
| `cargo test -p sendrook-engine --test i18n_codes m12a::` | ok. 6 passed; 0 failed |
| `cargo test -p sendrook-script --lib check::` | ok. 6 passed; 0 failed |
| `cargo test -p sendrook-app --features acceptance --test run_ipc ai_ipc` | ok. 4 passed; 0 failed |
| `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12a::` | ok. 6 passed; 0 failed |
| `cargo test -p sendrook-app --features acceptance --test contract` / `--test bindings` | ok. 65 / 16 passed |

Note: runner `ai_*` and acceptance suites need `--features acceptance` (or `fixture`); without it the filters match 0 tests and print `ok` — the AC table's "runner `ai_send::`" commands must carry the feature.

## AC verdicts

| AC | Mutations (killed/run) | Verdict |
|---|---|---|
| AC-01 | 4/4 (M01a–d) | PASS |
| AC-02 | 3/3 (M02a–c) | PASS |
| AC-03 | 8/8 (M03a–h) | PASS |
| AC-04 | 3/3 (M04a–c) | PASS |
| AC-05 | 10/10 (M05a–j; key placement, version, custom headers, preview mask) | PASS |
| AC-06 | 4/4 | PASS |
| AC-07 | 5/6 (M07c survived: Ollama last line without `\n` dropped — outside the AC clause) | PASS (P2 gap) |
| AC-08 | 7/7 (one-shot, TTL, settings fingerprint, 16-cap, bytes) | PASS |
| AC-09 | 3/8 — M09b/c/d/f/h SURVIVED | **FAIL** (P1) |
| AC-10 | 3/5 — M10d equivalent (while-loop re-cuts), M10e SURVIVED | PASS w/ P2 gap |
| AC-11 | 3/5 — M11c out-of-clause, M11e SURVIVED | **FAIL** (P1) |
| AC-12 | 4/5 — M12d equivalent (`send_options` never sets a jar, so `opts.cookies = None` is dead; no-cookie behavior is tested) | PASS |
| AC-13 | 8/8 (incl. key masking in provider error) | PASS |
| AC-14 | 10/10 (head/idle/total/cancel/truncate/range) | PASS |
| AC-15 | 4/5 — M15b (whitespace-only text segment) out-of-clause | PASS (P2) |
| AC-16 | 5/5 | PASS |
| AC-17 | 7/9 — M17e, M17i SURVIVED | **FAIL** (P1: M17i) |
| AC-18 | 5/6 — M18c SURVIVED | PASS w/ P2 gap |
| AC-19 | 5/5 | PASS |
| AC-20 | 2/2 (log fields) + cookies via M12d (equivalent); history/console not mutated | PASS (partial) |
| AC-21 | 3/4 run — M21d SURVIVED; M21e–h not run | **FAIL** (P1) |
| AC-31.a | not mutated directly; killed incidentally by M16e, M17f (`m12a::demo`, `ai_artifacts::ac31_a`) | PASS (indirect) |
| AC-32 | static gates run: no-new-crates 0, lock-unchanged OK, npm-unchanged OK, no-new-test-binaries OK, no-test-targets OK; gate mutations not run | not mutated |
| AC-33 | not mutated directly; killed incidentally by M05c (`ac33_b`), M12b/M20b (`ac33_e`) | not mutated (indirect kills) |
| AC-34 | not mutated directly; killed incidentally by M05g (`ac34_a_b`), M12a (`ac34_e`) | not mutated (indirect kills) |

## Findings

- **P1 AC-09 / AR-83 — masking layers not proven one by one.** `crates/engine/src/ai/context.rs` survivors: L62 final `mask_leaks` removed (M09b), L169 `secrets.scrub_bytes` removed (M09c), L172 `mask_json` removed (M09d), L42 raw response headers instead of masked `head` (M09f). The fixture's `/post` reply holds the JWT only in a field called `token`, which both `mask_json` and `mask_leaks` cover. It has no known secret value in the body and no sensitive response header. Deleting any single layer keeps AC-09 green, so a leak through response headers or a secret echoed in the body is untested.
- **P1 AC-11 / AR-83 — `Failed tests:` masking unproven.** `context.rs:204` dropping `mask_test` (M11e) survives: the failing `Status == 201` message never holds a secret.
- **P1 AC-17 — dry-run results unmasked.** `crates/engine/src/ai/artifacts.rs:68` dropping `assertions::mask_test` (M17i) survives: no dry-run row shows a snapshot secret.
- **P1 AC-21 (T15) — window stream slot never freed after a normal end.** `app/src-tauri/src/commands/ai.rs:93` dropping `state.ai_streams.end(&label,&stream_id)` (M21d) survives. No test sends twice in a row from the same window, so a regression that leaves every later send `ai.busy` goes unnoticed.
- P2 AC-10 — `crates/engine/src/ai.rs:35` `AI_BODY_LIMIT` 32_768→32_769 survives: tests compare against the constant, not the literal 32 768.
- P2 AC-07 — `ai.rs:488` Decoder ignores `splitter.finish()` (M07c) survives. The NDJSON unterminated last line is only unit-tested on the splitter.
- P2 AC-17 — `artifacts.rs:27` dry run on rows that have problems (M17e) survives: `results []` for invalid rows is not pinned.
- P2 AC-18 — `crates/script/src/check.rs:13` `HEADER_LINES` 2→0 survives: only a 1-line script's error line is pinned, and the clamp hides the bug.
- P2 — M11c (`context.rs:221` `Sent:` section added for a successful send) and M15b (`output.rs:111` whitespace-only text segment) are outside the clauses.
- Info: M10d (`context.rs:176`) and M12d (`ai.rs:317`) are equivalent mutants.

## Mutation log (122 run: 106 FAIL✓, 16 SURVIVED, 0 dirty)

| ID | file:line | mutation | result | first failing test |
|---|---|---|---|---|
| M01a | `crates/model/src/ai.rs:11` | `const DEFAULT_IDLE_SECS: u64 = 60;` → `const DEFAULT_IDLE_SECS: u64 = 61;` | FAIL✓ | ai::tests::ac01_b_default_ai_settings_are_off_with_a_60_second_idle_and_empty_kinds |
| M01b | `crates/model/src/ai.rs:22` | `#[serde(rename = "openai")]` → `#[serde(rename = "open_ai")]` | FAIL✓ | ai::tests::ac01_a_provider_kinds_serialize_to_their_names_and_as_str_matches |
| M01c | `crates/model/src/user.rs:71` | `#[serde(default, skip_serializing_if = "AiSettings::is_default")]` → `#[serde(default)]` | FAIL✓ | ai::tests::ac01_b_settings_without_ai_read_the_default_and_write_no_ai_key |
| M01d | `crates/model/src/ai.rs:83` | `#[serde(flatten)]⏎    pub extra: Extra,⏎}⏎⏎impl AiGateway` → `#[serde(skip)]⏎    pub extra: Extra,⏎}⏎⏎impl AiGateway` | FAIL✓ | ai::tests::ac01_e_gateway_settings_round_trip_with_default_scheme_and_unknown_keys |
| M02a | `crates/engine/src/error.rs:1244` | `Self::AiModelNotFound { .. } => "ai.model_not_found",` → `Self::AiModelNotFound { .. } => "ai.model_notfound",` | FAIL✓ | ai::wire::tests::ac13_a_status_errors_by_code |
| M02b | `crates/engine/src/error.rs:1345` | `Self::AiModelNotFound { model } => vec![("model", model.clone())],` → `Self::AiModelNotFound { model } => vec![("name", model.clone())],` | FAIL✓ | ai::wire::tests::ac13_a_status_errors_by_code |
| M02c | `crates/engine/src/error.rs:1013` | `    "ai.reply_truncated",⏎` → `∅` | FAIL✓ | m12a::ac02_a_ai_codes_are_in_their_table_and_never_in_both |
| M03a | `crates/engine/src/ai.rs:153` | `let provider = settings.provider.ok_or(EngineError::AiDisabled)?;` → `let provider = settings.provider.unwrap_or(AiProvider::Anthropic);` | FAIL✓ | ai_send::ac03_a_default_settings_are_disabled_and_nothing_is_sent |
| M03b | `crates/engine/src/ai.rs:84` | `Some(model) if !model.is_empty() => Ok(model.to_owned()),` → `Some(model) => Ok(model.to_owned()),` | FAIL✓ | ai_send::ac03_b_no_model_or_a_blank_first_model_is_model_missing |
| M03c | `crates/engine/src/ai.rs:100` | `if provider == AiProvider::Gateway && base.is_none() {` → `if false && base.is_none() {` | FAIL✓ | ai_send::ac03_c_a_missing_or_invalid_base_is_refused |
| M03d | `crates/engine/src/ai.rs:109` | `.filter(\|u\| matches!(u.scheme(), "http" \| "https"))` → `.filter(\|_\| true)` | FAIL✓ | ai_send::ac03_c_a_missing_or_invalid_base_is_refused |
| M03e | `crates/engine/src/ai.rs:111` | `if provider.needs_key() && url.scheme() == "http" && !is_loopback(&url…` → `if provider.needs_key() && url.scheme() == "http" && false {` | FAIL✓ | ai_models::ac33_e_insecure_base_or_credential_header_warns_without_request |
| M03f | `crates/engine/src/ai.rs:127` | `Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"…` → `Some(url::Host::Domain(_)) => true,` | FAIL✓ | ai_models::ac33_e_insecure_base_or_credential_header_warns_without_request |
| M03g | `crates/engine/src/ai/wire.rs:148` | `        \|\| reserved(&sensitive::HEADERS)⏎` → `∅` | FAIL✓ | ai::wire::tests::ac03_e_custom_header_names_checked |
| M03h | `crates/engine/src/ai.rs:216` | `let key = self.ai_api_key(provider).await?;` → `let key: Option<String> = self.ai_api_key(provider).await.ok().flatten…` | FAIL✓ | ai_send::ac03_f_no_key_prepares_but_send_is_key_missing |
| M04a | `crates/engine/src/secrets.rs:373` | `format!("sendrook/app/ai/{}", provider.as_str())` → `format!("sendrook/app/ai-{}", provider.as_str())` | FAIL✓ | ai_keys::ac01_c_ai_store_key_is_the_machine_key_of_the_provider |
| M04b | `crates/engine/src/secrets.rs:498` | `Ok(matches!(value, Ok(Some(v)) if !v.is_empty()))` → `Ok(matches!(value, Ok(Some(_))))` | FAIL✓ | ai_keys::ac04_d_an_empty_key_reads_as_no_key |
| M04c | `crates/engine/src/ai.rs:302` | `Ok(Some(value)) if !value.is_empty() => Ok(Some(value)),` → `Ok(Some(value)) => Ok(Some(value)),` | FAIL✓ | ai_send::ac04_d_an_empty_key_is_key_missing_at_send |
| M05a | `crates/engine/src/ai/wire.rs:115` | `if is_messages(p) {⏎        out.push(("anthropic-version"` → `if p == AiProvider::Anthropic {⏎        out.push(("anthropic-version"` | FAIL✓ | ai::wire::tests::ac05_a_gateway_bearer_headers_in_wire_order |
| M05b | `crates/engine/src/ai/wire.rs:122` | `(AiProvider::Gateway, AiAuthScheme::Bearer) \| (AiProvider::OpenAi, _)…` → `(AiProvider::Gateway, _) \| (AiProvider::OpenAi, _) => {` | FAIL✓ | ai::wire::tests::ac05_a_gateway_x_api_key_headers_carry_no_authorization |
| M05c | `crates/engine/src/ai/wire.rs:126` | `out.push(x_api_key())` → `out.push(bearer())` | FAIL✓ | ai::wire::tests::ac05_a_anthropic_headers_in_wire_order |
| M05d | `crates/engine/src/ai/wire.rs:131` | `if p == AiProvider::Gateway {⏎        out.extend(custom` → `if p != AiProvider::Gateway {⏎        out.extend(custom` | FAIL✓ | ai::wire::tests::ac05_a_gateway_bearer_headers_in_wire_order |
| M05e | `crates/engine/src/ai.rs:167` | `let key = provider.needs_key().then_some(MASK);` → `let key = provider.needs_key().then_some("sk-ant-1");` | FAIL✓ | ai_send::ac05_e_gateway_preview_shows_routing_headers_and_masks_the_key |
| M05f | `crates/engine/src/ai/wire.rs:109` | `        "text/event-stream"⏎` → `        "application/json"⏎` | FAIL✓ | ai::wire::tests::ac05_a_anthropic_headers_in_wire_order |
| M05g | `crates/engine/src/ai/wire.rs:73` | `out.insert("max_tokens".into(), max_tokens.into());⏎        if !system` → `if !system` | FAIL✓ | ai::wire::tests::ac05_a_anthropic_and_gateway_body_keys_in_wire_order |
| M05h | `crates/engine/src/ai.rs:228` | `Some(preview.body_text.clone()),` → `Some(format!("{} ", preview.body_text)),` | FAIL✓ | ai_send::ac05_b_anthropic_sends_the_preview_and_streams_the_reply |
| M05i | `crates/engine/src/ai/wire.rs:36` | `"https://api.anthropic.com"` → `"https://api.anthropic.co"` | FAIL✓ | ai::wire::tests::ac05_f_anthropic_default_endpoint |
| M05j | `crates/engine/src/ai/wire.rs:40` | `base.trim_end_matches('/')` → `base` | FAIL✓ | ai::wire::tests::ac05_d_anthropic_custom_base_keeps_its_path_with_or_without_slash |
| M06a | `crates/engine/src/ai/wire.rs:52` | `AiProvider::OpenAi => "/v1/chat/completions",` → `AiProvider::OpenAi => "/v1/chat/completion",` | FAIL✓ | ai::wire::tests::ac06_c_openai_compatible_base_keeps_its_path |
| M06b | `crates/engine/src/ai/wire.rs:37` | `"https://api.openai.com"` → `"https://api.openai.co"` | FAIL✓ | ai::wire::tests::ac06_d_openai_default_endpoint |
| M06c | `crates/engine/src/ai/wire.rs:187` | `if !is_messages(p) && data == "[DONE]" {` → `if false && data == "[DONE]" {` | FAIL✓ | ai::wire::tests::ac06_a_openai_sse_events |
| M06d | `crates/engine/src/ai/wire.rs:82` | `messages.push(json!({"role": "system", "content": system}));` → `let _ = system;` | FAIL✓ | ai::wire::tests::ac06_a_openai_body_keys_and_messages |
| M07a | `crates/engine/src/ai/wire.rs:107` | `"application/x-ndjson"` → `"text/event-stream"` | FAIL✓ | ai::wire::tests::ac07_a_ollama_body_and_headers |
| M07b | `crates/engine/src/ai/wire.rs:296` | `self.pending.extend_from_slice(rest);⏎        if self.pending.len() > …` → `self.pending.extend_from_slice(rest);⏎        if false {` | FAIL✓ | ai::wire::tests::ac07_c_ndjson_line_over_one_mib_is_an_error |
| M07c | `crates/engine/src/ai.rs:488` | `Self::Ndjson(splitter) => wire::decode_ndjson(&splitter.finish()?),` → `Self::Ndjson(_) => None,` | SURVIVED | — |
| M07d | `crates/engine/src/ai/wire.rs:295` | `self.pending.extend_from_slice(rest);⏎        if` → `let _ = rest;⏎        if` | FAIL✓ | ai::wire::tests::ac07_a_ndjson_splitter_joins_a_line_cut_across_chunks |
| M07e | `crates/engine/src/ai/wire.rs:38` | `"http://127.0.0.1:11434"` → `"http://127.0.0.1:11435"` | FAIL✓ | ai::wire::tests::ac07_c_ollama_default_endpoint |
| M07f | `crates/engine/src/ai/wire.rs:225` | `if value.get("done").and_then(Value::as_bool) == Some(true) {` → `if value.get("done").and_then(Value::as_bool) == Some(false) {` | FAIL✓ | ai::wire::tests::ac07_a_ndjson_lines_decode |
| M08a | `crates/engine/src/ai.rs:278` | `previews.remove(at).ok_or(EngineError::AiPreviewExpired)?` → `{ let p = &previews[at]; StoredPreview { preview: p.preview.clone(), s…` | FAIL✓ | ai_send::ac08_c_a_preview_sends_once |
| M08b | `crates/engine/src/ai.rs:281` | `if stored.at.elapsed() > ttl \|\| target(` → `if false \|\| target(` | FAIL✓ | ai_send::ac08_d_a_preview_expires_after_its_ttl |
| M08c | `crates/engine/src/ai.rs:281` | `\|\| target(&stored.settings) != target(current) {` → `\|\| false {` | FAIL✓ | ai_send::ac08_d_changed_gateway_headers_or_scheme_expire_the_preview |
| M08d | `crates/engine/src/ai.rs:372` | `        s.provider,⏎        model,` → `        s.provider,⏎        { let _ = model; None },` | FAIL✓ | ai_send::ac08_d_changed_models_expire_the_preview |
| M08e | `crates/engine/src/ai.rs:374` | `        s.gateway.auth_scheme,⏎        &s.gateway.custom_headers,` → `        AiAuthScheme::Bearer,⏎        &s.gateway.custom_headers,` | FAIL✓ | ai_send::ac08_d_changed_gateway_headers_or_scheme_expire_the_preview |
| M08f | `crates/engine/src/ai.rs:193` | `while previews.len() > AI_PREVIEWS_MAX {` → `while previews.len() > AI_PREVIEWS_MAX + 1 {` | FAIL✓ | ai_send::ac08_e_seventeen_previews_drop_the_first |
| M08g | `crates/engine/src/ai.rs:181` | `bytes: body_text.len() as u64,` → `bytes: body_text.len() as u64 + 1,` | FAIL✓ | ai_send::ac08_a_b_nothing_leaves_before_send_and_the_preview_is_what_is_sent |
| M09a | `crates/engine/src/ai/context.rs:35` | `        mask_template(&mut request);⏎` → `∅` | FAIL✓ | ai_context::ac09_a_context_of_post_json_holds_no_secret |
| M09b | `crates/engine/src/ai/context.rs:62` | `let (text, _) = mask_leaks(out.trim_end());` → `let text = out.trim_end().to_owned();` | SURVIVED | — |
| M09c | `crates/engine/src/ai/context.rs:169` | `if let Some(clean) = secrets.scrub_bytes(&bytes) {⏎        bytes = cle…` → `∅` | SURVIVED | — |
| M09d | `crates/engine/src/ai/context.rs:172` | `if let Some(clean) = mask_json(&bytes, true) {⏎        bytes = clean;⏎…` → `∅` | SURVIVED | — |
| M09e | `crates/engine/src/ai/context.rs:63` | `text.matches(MASK).count()` → `text.matches(MASK).count() + 1` | FAIL✓ | ai_context::ac09_c_masked_count_is_the_number_of_masks_in_the_context |
| M09f | `crates/engine/src/ai/context.rs:42` | `write_response(&mut out, &snapshot, &head);` → `let _ = &head; write_response(&mut out, &snapshot, &snapshot.headers);` | SURVIVED | — |
| M09g | `crates/engine/src/ai/context.rs:74` | `count += u32::try_from(hits).unwrap_or(u32::MAX);` → `count += 0 * u32::try_from(hits).unwrap_or(u32::MAX);` | FAIL✓ | ai::context::tests::ac09_f_mask_leaks_masks_a_jwt_in_free_text_and_counts_it |
| M09h | `crates/engine/src/ai/context.rs:105` | `let _ = write!(out, "\n{}: {}", h.key, h.value);` → `let _ = write!(out, "\n{}: {}", h.key, h.value.replace("{{", ""));` | SURVIVED | — |
| M10a | `crates/engine/src/ai/context.rs:162` | `if !snapshot.is_text() {` → `if false {` | FAIL✓ | Binary |
| M10b | `crates/engine/src/ai/context.rs:175` | `let cut = len > AI_BODY_LIMIT as u64 \|\| bytes.len() > AI_BODY_LIMIT;` → `let cut = false;` | FAIL✓ | ai_context::ac10_b_a_large_body_is_cut_to_the_limit_with_a_truncated_line |
| M10c | `crates/engine/src/ai/context.rs:43` | `        if ask.include_body {` → `        if true {` | FAIL✓ | ai_context::ac10_a_without_body_the_context_has_the_head_but_no_body |
| M10d | `crates/engine/src/ai/context.rs:176` | `bytes.truncate(AI_BODY_LIMIT);` → `bytes.truncate(AI_BODY_LIMIT * 2);` | SURVIVED | — |
| M10e | `crates/engine/src/ai.rs:35` | `pub const AI_BODY_LIMIT: usize = 32_768;` → `pub const AI_BODY_LIMIT: usize = 32_769;` | SURVIVED | — |
| M11a | `crates/engine/src/ai/context.rs:52` | `        if ask.include_error {⏎            write_failed_tests` → `        if true {⏎            write_failed_tests` | FAIL✓ | ai_context::ac11_c_without_include_error_no_error_nor_failed_tests |
| M11b | `crates/engine/src/ai/context.rs:56` | `    if ask.include_error⏎        && let Some(id) = ask.request_id` → `    if true⏎        && let Some(id) = ask.request_id` | FAIL✓ | ai_context::ac11_c_without_include_error_a_failed_send_adds_no_error |
| M11c | `crates/engine/src/ai/context.rs:221` | `    latest.error_code.as_ref()?;⏎` → `∅` | SURVIVED | — |
| M11d | `crates/engine/src/ai/context.rs:196` | `.filter(\|t\| !t.passed)` → `.filter(\|t\| t.passed)` | FAIL✓ | ai_context::ac11_b_a_failed_assertion_is_listed_under_failed_tests |
| M11e | `crates/engine/src/ai/context.rs:204` | `        mask_test(&mut test, secrets);⏎` → `        let _ = secrets;⏎` | SURVIVED | — |
| M12a | `crates/engine/src/ai.rs:391` | `settings.follow_redirects = false;` → `settings.follow_redirects = true;` | FAIL✓ | ai_models::ac34_e_a_redirect_is_a_provider_error_and_not_followed |
| M12b | `crates/engine/src/ai.rs:391` | `settings.follow_redirects = false;⏎    settings.max_redirects = 0;` → `settings.follow_redirects = true;⏎    settings.max_redirects = 5;` | FAIL✓ | ai_models::ac33_e_a_redirect_warns_and_is_not_followed |
| M12c | `crates/engine/src/ai.rs:393` | `settings.verify_tls = true;` → `settings.verify_tls = false;` | FAIL✓ | ai_send::rules::ac12_b_tls_is_checked_even_when_defaults_turn_it_off |
| M12d | `crates/engine/src/ai.rs:317` | `        opts.cookies = None;⏎` → `∅` | SURVIVED | — |
| M12e | `crates/engine/src/ai.rs:319` | `opts.proxy = Some(Arc::new(Direct));` → `let _ = Direct;` | FAIL✓ | ai_send::rules::ac12_a_a_manual_proxy_is_not_used_for_loopback |
| M13a | `crates/engine/src/ai/wire.rs:242` | `401 \| 403 => EngineError::AiKeyInvalid,` → `401 => EngineError::AiKeyInvalid,` | FAIL✓ | ai::wire::tests::ac13_a_status_errors_by_code |
| M13b | `crates/engine/src/ai/wire.rs:247` | `retry_after.map_or("0", str::trim)` → `retry_after.map_or("1", str::trim)` | FAIL✓ | ai::wire::tests::ac13_a_status_errors_by_code |
| M13c | `crates/engine/src/ai/wire.rs:257` | `Some(k) if !k.is_empty() => raw.replace(k, "***"),` → `Some(k) if !k.is_empty() => raw.to_owned(),` | FAIL✓ | ai::wire::tests::ac13_b_provider_error_masks_the_key |
| M13d | `crates/engine/src/ai/wire.rs:260` | `masked.char_indices().nth(AI_MESSAGE_LIMIT)` → `masked.char_indices().nth(AI_MESSAGE_LIMIT * 2)` | FAIL✓ | ai::wire::tests::ac13_b_provider_error_message_is_cut_to_512_chars |
| M13e | `crates/engine/src/ai/wire.rs:196` | `if kind == "error" \|\| value.get("error").is_some() {` → `if false {` | FAIL✓ | ai::wire::tests::ac05_a_anthropic_sse_events |
| M13f | `crates/engine/src/ai.rs:536` | `if !(200..300).contains(&status) {` → `if !(200..600).contains(&status) {` | FAIL✓ | ai_send::rules::ac12_c_a_redirect_is_not_followed |
| M13g | `crates/engine/src/ai.rs:668` | `                cause: e.code().to_owned(),⏎            },⏎        };⏎…` → `                cause: { let _ = e; "x".to_owned() },⏎            },⏎ …` | FAIL✓ | ai_send::rules::ac12_b_tls_is_checked_even_when_defaults_turn_it_off |
| M13h | `crates/engine/src/ai/wire.rs:243` | `404 => EngineError::AiModelNotFound {` → `405 => EngineError::AiModelNotFound {` | FAIL✓ | ai::wire::tests::ac13_a_status_errors_by_code |
| M14a | `crates/engine/src/ai.rs:641` | `            () = tokio::time::sleep(self.idle) => Err(Stop::Idle),⏎` → `∅` | FAIL✓ | ai_send::rules::ac14_b_a_silent_stream_is_an_idle_timeout |
| M14b | `crates/engine/src/ai.rs:239` | `idle: Duration::from_secs(user.ai.stream_idle_timeout_sec),` → `idle: Duration::from_secs(user.ai.stream_idle_timeout_sec * 10),` | FAIL✓ | ai_send::rules::ac14_b_a_silent_stream_is_an_idle_timeout |
| M14c | `crates/engine/src/ai.rs:639` | `            () = cancel.cancelled() => Err(Stop::Cancelled),⏎` → `∅` | FAIL✓ | ai_send::rules::ac14_d_cancel_after_the_first_delta_keeps_its_text |
| M14d | `crates/engine/src/ai.rs:640` | `            () = tokio::time::sleep_until(deadline) => Err(Stop::Total…` → `∅` | FAIL✓ | ai_send::rules::ac14_c_a_slow_reply_is_a_total_timeout |
| M14e | `crates/engine/src/ai.rs:390` | `settings.timeout_ms = head_ms;` → `settings.timeout_ms = head_ms * 10;` | FAIL✓ | ai_send::rules::ac14_a_a_late_head_is_a_head_timeout |
| M14f | `crates/engine/src/ai.rs:594` | `let mut cut = room.min(delta.len());` → `let mut cut = delta.len(); let _ = room;` | FAIL✓ | ai_send::rules::ac14_e_a_long_reply_is_cut_with_a_warning |
| M14g | `crates/engine/src/settings.rs:302` | `if !(1..=3600).contains(&idle) {` → `if !(0..=3600).contains(&idle) {` | FAIL✓ | ai_send::rules::ac14_f_the_idle_timeout_must_be_within_1_to_3600 |
| M14h | `crates/engine/src/ai.rs:659` | `phase: "idle".into(),` → `phase: "total".into(),` | FAIL✓ | ai_send::rules::ac14_b_a_silent_stream_is_an_idle_timeout |
| M14i | `crates/engine/src/ai.rs:655` | `                return AiEvent::Cancelled {⏎                    text: …` → `                return AiEvent::Cancelled {⏎                    text: …` | FAIL✓ | ai_send::rules::ac14_d_cancel_after_the_first_delta_keeps_its_text |
| M14j | `crates/engine/src/settings.rs:302` | `if !(1..=3600).contains(&idle) {` → `if !(1..=3601).contains(&idle) {` | FAIL✓ | ai_send::rules::ac14_f_the_idle_timeout_must_be_within_1_to_3600 |
| M15a | `crates/engine/src/ai/output.rs:30` | `Some(kind) if artifacts < MAX_ARTIFACTS => {` → `Some(kind) if artifacts <= MAX_ARTIFACTS => {` | FAIL✓ | ai::output::tests::ac15_c_sixth_artifact_fence_becomes_code |
| M15b | `crates/engine/src/ai/output.rs:111` | `    if !text.trim().is_empty() {` → `    if !text.is_empty() {` | SURVIVED | — |
| M15c | `crates/engine/src/ai/output.rs:122` | `"sendrook-test" => Some(AiArtifactKind::Test),` → `"sendrook-tests" => Some(AiArtifactKind::Test),` | FAIL✓ | ai::output::tests::ac15_b_sendrook_fences_are_artifacts_in_order |
| M15d | `crates/engine/src/ai/output.rs:31` | `                artifacts += 1;⏎` → `∅` | FAIL✓ | ai::output::tests::ac15_c_sixth_artifact_fence_becomes_code |
| M15e | `crates/engine/src/ai/output.rs:50` | `    push_text(&mut segments, &text[pos..]);⏎    segments` → `    segments` | FAIL✓ | ai::output::tests::ac15_a_json_fence_between_text_is_code |
| M16a | `crates/engine/src/ai.rs:332` | `if request.kind != RequestKind::Http {` → `if false && request.kind != RequestKind::Http {` | FAIL✓ | ai_artifacts::ac16_e_open_unsaved_refuses_a_graphql_request |
| M16b | `crates/engine/src/ai.rs:338` | `        request.id = Id::new();⏎` → `∅` | FAIL✓ | ai_artifacts::ac16_b_c_open_unsaved_is_a_draft_sent_only_by_the_test |
| M16c | `crates/engine/src/ai.rs:349` | `            dirty: false,⏎            conflict: None,` → `            dirty: true,⏎            conflict: None,` | FAIL✓ | ai_artifacts::ac16_b_c_open_unsaved_is_a_draft_sent_only_by_the_test |
| M16d | `crates/engine/src/ai/output.rs:129` | `map_err(\|_\| "curl".to_owned())` → `map_err(\|_\| "curl_".to_owned())` | FAIL✓ | ai::output::tests::ac16_d_non_curl_fence_is_invalid_request |
| M16e | `crates/engine/src/ai/output.rs:130` | `seg.request = Some(request);` → `let _ = request;` | FAIL✓ | ai::output::tests::ac16_a_curl_fence_becomes_get_request |
| M17a | `crates/engine/src/ai/output.rs:136` | `if rows.len() > MAX_ASSERTIONS {` → `if rows.len() > MAX_ASSERTIONS + 1 {` | FAIL✓ | ai::output::tests::ac17_d_fifty_one_rows_is_too_many |
| M17b | `crates/engine/src/ai/output.rs:155` | `AssertTarget::Schema { .. } \| AssertTarget::OpenApi { .. } => false,` → `AssertTarget::Schema { .. } \| AssertTarget::OpenApi { .. } => true,` | FAIL✓ | ai::output::tests::ac17_d_schema_target_names_its_row |
| M17c | `crates/engine/src/ai/output.rs:161` | `.size_limit(REGEX_SIZE_LIMIT)` → `.size_limit(REGEX_SIZE_LIMIT * 100)` | FAIL✓ | ai::output::tests::ac17_d_regex_over_size_limit_names_its_row |
| M17d | `crates/engine/src/ai/output.rs:154` | `AssertTarget::JsonPath { path } => JsonPath::parse(path).is_ok(),` → `AssertTarget::JsonPath { path } => { let _ = path; true }` | FAIL✓ | ai::output::tests::ac17_d_bad_json_path_names_its_row |
| M17e | `crates/engine/src/ai/artifacts.rs:27` | `            && artifact.problems.is_empty()⏎` → `∅` | SURVIVED | — |
| M17f | `crates/engine/src/ai/artifacts.rs:30` | `artifact.results = dry_run(engine, id, &artifact.assertions).await;` → `artifact.results = { let _ = id; vec![] };` | FAIL✓ | ai_artifacts::ac17_a_mockup_rows_are_dry_run_on_the_response |
| M17g | `crates/engine/src/ai/artifacts.rs:47` | `        status: snapshot.status,⏎` → `        status: 201,⏎` | FAIL✓ | ai_artifacts::ac17_a_mockup_rows_are_dry_run_on_the_response |
| M17h | `crates/engine/src/ai/output.rs:135` | `map_err(\|_\| "json".to_owned())` → `map_err(\|_\| "json_".to_owned())` | FAIL✓ | ai::output::tests::ac17_d_broken_json_is_reason_json |
| M17i | `crates/engine/src/ai/artifacts.rs:68` | `        assertions::mask_test(test, &known);⏎` → `        let _ = (&test, &known);⏎` | SURVIVED | — |
| M18a | `crates/script/src/check.rs:18` | `    if code.len() > CHECK_LIMIT {` → `    if false {` | FAIL✓ | check::tests::ac18_c_script_over_limit_is_error |
| M18b | `crates/script/src/check.rs:39` | `                Err(error(line, message))` → `                { let _ = (line, message); Ok(()) }` | FAIL✓ | ai::output::tests::ac18_c_broken_test_script_is_reason_syntax |
| M18c | `crates/script/src/check.rs:13` | `const HEADER_LINES: u32 = 2;` → `const HEADER_LINES: u32 = 0;` | SURVIVED | — |
| M18d | `crates/engine/src/ai/output.rs:167` | `if seg.raw.len() > sendrook_script::CHECK_LIMIT {` → `if false {` | FAIL✓ | ai::output::tests::ac18_c_test_script_over_64_kib_is_too_large |
| M18e | `crates/engine/src/ai/output.rs:170` | `map_err(\|_\| "syntax".to_owned())` → `map_err(\|_\| "syntax_".to_owned())` | FAIL✓ | ai::output::tests::ac18_c_broken_test_script_is_reason_syntax |
| M18f | `crates/engine/src/ai/output.rs:171` | `seg.script = Some(seg.raw.clone());` → `seg.script = None;` | FAIL✓ | ai::output::tests::ac18_d_valid_test_script_is_kept |
| M19a | `crates/engine/src/ai/prompt.rs:20` | `format!("{SYSTEM}\n\nReply in {locale}.")` → `format!("{SYSTEM}\n\nReply in {}.", locale.len())` | FAIL✓ | ai::wire::tests::ac19_b_system_prompt_names_fences_and_reply_locale |
| M19b | `crates/engine/src/ai/prompt.rs:25` | `format!("{context_text}\n\nQuestion: {question}")` → `format!("{context_text}\nQuestion: {question}")` | FAIL✓ | ai::wire::tests::ac19_c_user_message_is_context_then_question |
| M19c | `crates/engine/src/ai/prompt.rs:15` | `- ```sendrook-test: a JavaScript` → `- ```test: a JavaScript` | FAIL✓ | ai::wire::tests::ac19_b_system_prompt_names_fences_and_reply_locale |
| M19d | `crates/engine/src/ai.rs:155` | `if ask.question.trim().is_empty() {` → `if ask.question.is_empty() {` | FAIL✓ | ai_context::ac19_d_a_blank_question_is_question_empty |
| M19e | `crates/engine/src/ai/wire.rs:74` | `if !system.is_empty() {⏎            out.insert("system"` → `if false {⏎            out.insert("system"` | FAIL✓ | ai::wire::tests::ac05_a_anthropic_and_gateway_body_keys_in_wire_order |
| M20a | `crates/engine/src/ai.rs:256` | `            bytes = preview.bytes,⏎` → `            bytes = preview.bytes,⏎            body = %preview.body_te…` | FAIL✓ | ai_send::rules::ac20_b_the_log_has_no_secret_question_body_or_reply |
| M20b | `crates/engine/src/ai.rs:256` | `            bytes = preview.bytes,⏎` → `            bytes = preview.bytes,⏎            key = ?key,⏎` | FAIL✓ | ai_send::rules::ac20_b_the_log_has_no_secret_question_body_or_reply |
| M21a | `app/src-tauri/src/commands/ai.rs:30` | `if streams.contains_key(label) {` → `if false {` | FAIL✓ | ai_ipc::ac21_d_cancel_ends_the_stream_and_a_second_send_is_busy |
| M21b | `app/src-tauri/src/commands/ai.rs:105` | `let _ = emit_to(&app, &label, &name, event);` → `for w in app.webview_windows().keys() { let _ = emit_to(&app, w, &name…` | FAIL✓ | ai_ipc::ac21_c_stream_reaches_only_the_calling_window |
| M21c | `app/src-tauri/src/commands/ai.rs:58` | `running.map(\|(_, cancel)\| cancel.cancel()).is_some()` → `running.is_some()` | FAIL✓ | ai_ipc::ac21_d_cancel_ends_the_stream_and_a_second_send_is_busy |
| M21d | `app/src-tauri/src/commands/ai.rs:93` | `    state.ai_streams.end(&label, &stream_id);⏎` → `∅` | SURVIVED | — |

Verdict: **NEEDS-FIX** (test gaps; no product defect observed).
