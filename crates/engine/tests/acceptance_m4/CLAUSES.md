# M4 import-export — clause → acceptance test

Suites (all gated by feature `acceptance`):

| Suite | Path | Run |
|---|---|---|
| import | `crates/import/tests/acceptance_m4/` | `cargo test -p sendrook-import --features acceptance --test acceptance m4::` |
| engine | `crates/engine/tests/acceptance_m4/` | `cargo test -p sendrook-engine --features acceptance --test acceptance m4::` |
| cli | `crates/cli/tests/acceptance_m4/` | `cargo test -p sendrook-cli --features acceptance --test acceptance m4::` |
| app | `app/src-tauri/tests/acceptance_m4/` | `cargo test -p sendrook-app --features acceptance --test acceptance m4::` |
| ui | `app/ui/tests/acceptance/m4/` | `pnpm -C app/ui test:acceptance tests/acceptance/m4` |

Hand-built fixtures (D8, no real team data): `crates/import/tests/acceptance_m4/fixtures/`
(shared by the engine, CLI and app suites).

| Clause | Test |
|---|---|
| AC-01.a | import `postman::ac01_a_tree_in_file_order_with_fresh_distinct_ulids` |
| AC-01.b | import `postman::ac01_b_query_without_disabled_param_and_disabled_rows_kept` |
| AC-01.c | import `postman::ac01_c_path_variable_becomes_path_param` |
| AC-01.d | import `postman::ac01_d_body_modes_of_shop_api`, `postman::ac01_d_file_mode_is_binary_and_graphql_is_raw_json` |
| AC-01.e | import `postman::ac01_e_auth_kinds_map_to_the_same_values` |
| AC-01.f | import `postman::ac01_f_unsupported_auth_is_none_never_inherit_with_warning` |
| AC-01.g | import `postman::ac01_g_events_kept_verbatim_on_request_folder_and_collection` |
| AC-01.h | import `postman::ac01_h_response_becomes_example_of_its_request` |
| AC-01.i | import `postman::ac01_i_collection_variables_templates_and_unknown_keys_kept` |
| AC-01.j | import `postman::ac01_j_v2_0_schema_gives_the_same_import`, `postman::ac01_j_postman_v1_is_unsupported_version` |
| AC-01.k | import `postman::ac01_k_goldens_of_every_postman_fixture_match` |
| AC-01.l | import `postman::ac01_l_disabled_body_is_none_with_warning` |
| AC-01.m | import `postman::ac01_m_item_not_an_array_is_invalid_at_collection` |
| AC-02.a | import `postman::ac02_a_environment_with_secret_row_and_imported_secret` |
| AC-02.b | import `postman::ac02_b_globals_rows_and_globals_secret` |
| AC-02.c | engine `import::ac02_c_secret_row_on_disk_value_in_store_only` |
| AC-02.d | engine `import::ac02_d_env_name_clash_renamed_never_an_error` |
| AC-02.e | engine `import::ac02_e_existing_global_kept_new_keys_appended` |
| AC-02.f | engine `import::ac02_f_demo_imported_env_sends_list_orders_with_secret_token` |
| AC-03.a | import `insomnia::ac03_a_workspace_group_and_meta_sort_key_order` |
| AC-03.b | import `insomnia::ac03_b_underscore_templates_rewritten_and_tags_kept_with_warning` |
| AC-03.c | import `insomnia::ac03_c_base_env_to_collection_vars_flattened_and_sub_env` |
| AC-03.d | import `insomnia::ac03_d_bodies_auth_and_disabled_rows` |
| AC-03.e | import `insomnia::ac03_e_unsupported_resources_skipped_one_warning_each` |
| AC-03.f | import `insomnia::ac03_f_v5_yaml_equals_v4` |
| AC-03.g | import `insomnia::ac03_g_export_format_3_is_unsupported_version` |
| AC-04.a | import `openapi::ac04_a_petstore_collection_base_url_tag_folder_and_summary_names`, `openapi::ac04_a_name_falls_back_to_operation_id_then_method_path` |
| AC-04.b | import `openapi::ac04_b_path_params_and_query_params` |
| AC-04.c | import `openapi::ac04_c_local_refs_resolved_and_body_from_example_or_schema` |
| AC-04.d | import `openapi::ac04_d_response_examples_and_description` |
| AC-04.e | import `openapi::ac04_e_openapi_3_1_same_requests_and_nullable_type_as_string` |
| AC-04.f | import `openapi::ac04_f_cycle_external_ref_second_server_and_untagged_operation` |
| AC-04.g | import `openapi::ac04_g_security_schemes_to_auth` |
| AC-04.h | import `openapi::ac04_h_swagger_2_is_unsupported_version` |
| AC-05.a | import `curl::ac05_a_chrome_bash_fixture` |
| AC-05.b | import `curl::ac05_b_chrome_cmd_fixture` |
| AC-05.c | import `curl::ac05_c_firefox_bash_fixture` |
| AC-05.d | import `curl::ac05_d_auth_flags_map_to_auth_without_authorization_header`, `curl::ac05_d_m1_user_fixture_now_expects_basic_auth` |
| AC-05.e | import `curl::ac05_e_unsupported_option_warns_with_position_and_request_still_made` |
| AC-05.f | engine `import::ac05_f_import_curl_replaces_draft_keeping_id_and_name` |
| AC-06.a | import `detect::ac06_a_detect_by_content_whatever_the_file_name` |
| AC-06.b | import `detect::ac06_b_unknown_har_and_empty` |
| AC-06.c | import `detect::ac06_c_broken_json_reports_line_and_column`, `detect::ac06_c_broken_yaml_reports_line_and_column` |
| AC-06.d | import `detect::ac06_d_random_bytes_never_panic`, `detect::ac06_d_random_text_never_panics`, `detect::ac06_d_every_fixture_cut_at_multiples_of_97_never_panics` |
| AC-06.e | import `detect::ac06_e_deep_nesting_is_json_error_not_stack_overflow` |
| AC-07.a | engine `import::ac07_a_preview_counts_only_and_writes_nothing` |
| AC-07.b | engine `import::ac07_b_commit_writes_tree_example_body_and_bumps_revision_once` |
| AC-07.c | engine `import::ac07_c_commit_under_folder_turns_collection_into_folder` |
| AC-07.d | engine `import::ac07_d_undo_deletes_created_items_and_keeps_env` |
| AC-07.e | engine `import::ac07_e_expired_preview_and_stale_revision_write_nothing` |
| AC-07.f | engine `import::ac07_f_locked_store_fails_before_writing` |
| AC-07.g | engine `import::ac07_g_plaintext_credential_in_imported_request_warns` |
| AC-07.h | engine `import::ac07_h_too_large_unreadable_and_no_secret_in_errors` |
| AC-07.i | engine `import::ac07_i_preview_text_curl` |
| AC-07.j | **[manual]** real team Postman data, not committed — demo at ship |
| AC-08.a | import `curl_export::ac08_a_head_is_dash_i_and_get_with_body_keeps_x_get` |
| AC-08.b | import `curl_export::ac08_b_form_keys_and_values_percent_encoded`; engine `export::ac08_b_form_payload_is_the_body_sendrook_sends` |
| AC-08.c | import `curl_export::ac08_c_digest_sigv4_redirects_and_proxy_flags_mask_secrets` |
| AC-08.d | import `curl_export::ac08_d_every_golden_case_but_head_round_trips` |
| AC-08.e | engine `export::ac08_e_automatic_content_type_only_when_transport_adds_it` |
| AC-09.a | import `snippet::ac09_a_four_languages_match_goldens` |
| AC-09.b | import `snippet::ac09_b_hard_literal_decodes_back_in_every_language` |
| AC-09.c | import `snippet::ac09_c_form_keeps_order_and_duplicate_keys` |
| AC-09.d | import `snippet::ac09_d_multipart_and_binary_use_absolute_paths` |
| AC-09.e | import `snippet::ac09_e_unsupported_setting_and_auth_comment_and_warn` |
| AC-09.f | **[manual]** run the copied python-requests snippet with `python3` against a real server |
| AC-10.a | import `snippet::ac10_a_httpie_wget_php_kotlin_match_goldens` |
| AC-10.b | import `snippet::ac10_b_java_csharp_swift_match_goldens` |
| AC-10.c | import `snippet::ac10_c_literals_decode_in_seven_languages_with_language_rules` |
| AC-10.d | import `snippet::ac10_d_forbidden_headers_wget_multipart_and_httpie_digest` |
| AC-11.a | engine `export::ac11_a_environment_variables_substituted` |
| AC-11.b | engine `export::ac11_b_secret_variable_kept_and_store_not_read` |
| AC-11.c | engine `export::ac11_c_typed_credentials_masked_with_location` |
| AC-11.d | engine `export::ac11_d_template_value_kept_and_auth_tab_never_leaks` |
| AC-11.e | engine `export::ac11_e_no_language_leaks_typed_or_secret_values` |
| AC-11.f | engine `export::ac11_f_copy_curl_path_masks_typed_authorization` |
| AC-11.g | engine `export::ac11_g_folder_is_not_a_request` |
| AC-11.h | engine `export::ac11_h_auth_generated_and_already_masked_values_not_rewarned` (Basic/Bearer auth tab, typed `***`); OAuth2 cached-token header masking stays covered by `acceptance_m3b` |
| AC-12.a | import `postman_export::ac12_a_schema_name_and_item_order` |
| AC-12.b | import `postman_export::ac12_b_url_rows_path_variables_and_secret_variable_empty` |
| AC-12.c | import `postman_export::ac12_c_literal_auth_credential_masked_template_kept` |
| AC-12.d | engine `export_collection::ac12_d_literal_header_masked_in_saved_file` |
| AC-12.e | import `postman_export::ac12_e_examples_to_response_and_scripts_to_event` |
| AC-12.f | import `postman_export::ac12_f_round_trip_through_postman_parse` |
| AC-12.g | import `postman_export::ac12_g_folder_exported_as_collection_of_its_own`; engine `export_collection::ac12_g_folder_exported_as_collection_of_its_children` |
| AC-12.h | engine `export_collection::ac12_h_atomic_write_and_stable_errors` |
| AC-12.i | engine `export_collection::ac12_i_example_body_over_1_mib_skipped_with_warning` |
| AC-13.a | cli `ac13_a_import_writes_workspace_prints_counts_and_translated_warnings` |
| AC-13.b | cli `ac13_b_dry_run_prints_counts_and_writes_nothing` |
| AC-13.c | cli `ac13_c_broken_file_and_non_workspace_exit_1` |
| AC-13.d | cli `ac13_d_snippet_to_stdout_equals_engine_text_plus_one_newline` |
| AC-13.e | cli `ac13_e_postman_to_file_or_stdout_equals_engine_export` |
| AC-13.f | cli `ac13_f_unknown_format_is_usage_error_and_postman_needs_a_container` |
| AC-14.a | app `ac14_a_new_commands_registered_bound_permitted_and_thin`, `ac14_a_request_export_curl_is_gone`, `ac14_a_import_preview_then_commit_emits_workspace_changed`, `ac14_a_snippet_on_request_and_folder`, `ac14_a_collection_export_writes_postman_file` |
| AC-14.b | ui `m4/import.test.ts` › `AC-14.b import dialog` (5 tests) |
| AC-14.c | ui `m4/import.test.ts` › `AC-14.c import dialog edges` (3 tests) |
| AC-14.d | ui `m4/snippet.test.ts` › `AC-14.d code snippet dialog` (4 tests) |
| AC-14.e | ui `m4/snippet.test.ts` › `AC-14.e Postman export and Copy as cURL` (4 tests) |
| AC-14.f | ui `m4/locales.test.ts` (4 tests) |
| AC-14.g | **[manual]** visual design-system check of the dialogs (light/dark, focus, spacing) |
| AC-15.a | import `purity::ac15_a_import_depends_on_model_and_serde_only`, `purity::ac15_a_app_and_cli_do_not_depend_on_import` |
| AC-15.b | engine `codes::ac15_b_d10_codes_registered_with_en_and_vi_messages` |
| AC-15.c | import `openapi::ac15_c_openapi_fixture_source_and_license_recorded` |
| AC-15.d | gate run, not a test: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, `cargo deny check licenses bans`, `pnpm -C app/ui check`, `pnpm -C app/ui test` (TZ) |
