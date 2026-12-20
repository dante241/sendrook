#![cfg(feature = "acceptance")]
//! Acceptance suite of phase M3B (auth-net) for the engine: public `Engine` API, local
//! servers/providers/proxies/TLS, temp workspaces and an injected `MemoryStore` (no OS
//! keychain, no internet, no browser). Run:
//! `cargo test -p sendrook-engine --features acceptance --test acceptance m3b::`.
//!
//! Not covered here: AC-05, AC-10, AC-16, AC-19, AC-21.e/f (UI), AC-03.e/f and AC-11
//! (CLI, except the engine half of AC-11.c), AC-12 (`sendrook-auth` suite), AC-22.c
//! (app), AC-22.e (CI commands), `[manual]` AC-02.i, AC-09.n, AC-17.i.
//!
//! Clause → test
//! - AC-01.a → secrets::ac01_a_saved_env_has_secret_flag_empty_value_and_no_value_anywhere
//! - AC-01.b → secrets::ac01_b_secret_false_is_skipped_and_serializes_like_m3
//! - AC-01.c → secrets::ac01_c_format_version_rises_to_4_only_with_secret_and_never_drops
//! - AC-01.d → secrets::ac01_d_format_5_opens_read_only_without_overwrite
//! - AC-01.e → secrets::ac01_e_hand_edited_secret_value_warns_is_not_sent_and_is_cleared
//! - AC-01.f → secrets::ac01_f_random_secret_workspaces_round_trip_without_values
//! - AC-02.a → secrets::ac02_a_secret_set_writes_store_only_and_bumps_vars_revision
//! - AC-02.b → secrets::ac02_b_store_key_per_scope
//! - AC-02.c → secrets::ac02_c_secret_set_on_missing_or_plain_row_is_not_secret
//! - AC-02.d → secrets::ac02_d_config_saves_never_change_stored_secret
//! - AC-02.e → secrets::ac02_e_removing_row_flag_or_env_deletes_store_entry
//! - AC-02.f → secrets::ac02_f_secret_reveal_returns_value_or_none
//! - AC-02.g → secrets::ac02_g_only_referenced_secret_loaded_once_per_session
//! - AC-02.h → secrets::ac02_h_chained_dependency_gets_real_secret
//! - AC-03.a → secrets::ac03_a_unavailable_store_keeps_template_and_warns
//! - AC-03.b → secrets::ac03_b_strict_unavailable_fails_before_network
//! - AC-03.c → secrets::ac03_c_age_file_store_round_trip_and_bad_passphrase
//! - AC-03.d → secrets::ac03_d_fallback_store_locked_then_unlocked
//! - AC-04.a → secrets::ac04_a_console_masks_url_header_and_body
//! - AC-04.b → secrets::ac04_b_variable_context_has_no_secret_value
//! - AC-04.c → secrets::ac04_c_env_list_and_item_config_dtos_have_empty_values
//! - AC-04.d → secrets::ac04_d_export_curl_and_auto_headers_keep_template_without_store_reads
//! - AC-04.e → secrets::ac04_e_sent_tab_shows_real_wire_value
//! - AC-04.f → secrets::ac04_f_saved_example_masks_secret
//! - AC-04.g → secrets::ac04_g_errors_never_carry_secret_value
//! - AC-06.a → secrets::ac06_a_unknown_auth_keys_kept_and_load_save_is_byte_identical, secrets::ac06_a_unknown_auth_key_in_any_position_survives_a_rewrite
//! - AC-06.b → secrets::ac06_b_c_basic_none_inherit_layout_and_version
//! - AC-06.c → secrets::ac06_b_c_basic_none_inherit_layout_and_version
//! - AC-06.d → secrets::ac06_d_collection_or_folder_auth_raises_format_version
//! - AC-06.e → secrets::ac06_e_unknown_auth_type_is_parse_error_naming_file
//! - AC-06.f → secrets::ac06_f_request_edit_auth_and_set_item_config_auth
//! - AC-06.g → secrets::ac06_g_random_auth_round_trips
//! - AC-07.a → auth::ac07_a_collection_basic_inherited_with_auth_origin
//! - AC-07.b → auth::ac07_b_nearest_non_inherit_wins
//! - AC-07.c → auth::ac07_c_api_key_header_and_query_after_request_params
//! - AC-07.d → auth::ac07_d_auth_fields_use_request_scopes_and_report_undefined
//! - AC-07.e → auth::ac07_e_user_header_wins_with_warning
//! - AC-07.f → auth::ac07_f_console_masks_every_auth_generated_value
//! - AC-07.g → auth::ac07_g_inherited_auth_reports_owner
//! - AC-07.h → auth::ac07_h_execute_and_send_for_tab_send_the_same_basic
//! - AC-07.i → auth::ac07_i_secret_in_auth_field_loaded_lazily_and_masked
//! - AC-08.a → auth::ac08_a_digest_md5_two_requests_with_injected_cnonce
//! - AC-08.b → auth::ac08_b_digest_sha256_auth_int_hashes_encoded_body
//! - AC-08.c → auth::ac08_c_second_401_no_loop, auth::ac08_c_challenge_without_nonce_is_invalid
//! - AC-08.d → auth::ac08_d_stale_nonce_retries_exactly_once_more
//! - AC-08.e → auth::ac08_e_same_origin_redirect_recomputes_for_new_uri
//! - AC-08.f → auth::ac08_f_cross_origin_hop_drops_auth_and_user_credentials
//! - AC-09.a → oauth2::ac09_a_client_credentials_basic_and_body_client_auth
//! - AC-09.b → oauth2::ac09_b_token_request_has_own_masked_console_entry
//! - AC-09.c → oauth2::ac09_c_second_send_uses_cached_token
//! - AC-09.d → oauth2::ac09_d_refresh_59s_before_expiry
//! - AC-09.e → oauth2::ac09_e_invalid_grant_refresh_client_credentials_refetches_silently, oauth2::ac09_e_invalid_grant_refresh_auth_code_needs_login
//! - AC-09.f → oauth2::ac09_f_token_endpoint_error_fails_before_target
//! - AC-09.g → oauth2::ac09_g_auth_code_pkce_over_loopback
//! - AC-09.h → oauth2::ac09_h_state_mismatch_closes_listener, oauth2::ac09_h_no_callback_times_out_after_five_minutes, oauth2::ac09_h_cancel_and_unknown_flow, oauth2::ac09_h_cancel_interrupts_a_slow_password_token_request
//! - AC-09.i → oauth2::ac09_i_listener_loopback_only_and_non_loopback_callback_rejected
//! - AC-09.j → oauth2::ac09_j_token_in_secret_store_reused_per_env_and_fingerprint, oauth2::ac09_j_no_env_key_uses_none
//! - AC-09.k → oauth2::ac09_k_preview_never_calls_provider_and_masks_cached_token
//! - AC-09.l → oauth2::ac09_l_concurrent_sends_single_flight
//! - AC-09.m → oauth2::ac09_m_token_request_uses_request_proxy
//! - AC-11.c → cookies::ac11_c_engine_cookies_import_export_json
//! - AC-13.a → auth::ac13_a_sigv4_header_query_and_session_token_verify
//! - AC-13.b → auth::ac13_b_sigv4_signs_encoded_multipart_and_binary_bodies
//! - AC-13.c → auth::ac13_c_jwt_hs256_header_and_rs256_key_path
//! - AC-13.d → auth::ac13_d_oauth1_header_and_query_verify
//! - AC-13.e → oauth2::ac13_e_password_grant_form, oauth2::ac13_e_device_code_pending_slow_down_token_intervals, oauth2::ac13_e_device_code_denied_and_expired
//! - AC-13.f → auth::ac13_f_jwt_execute_and_send_for_tab_match
//! - AC-14.a → cookies::ac14_a_set_cookie_sent_back_with_cookie_jar_origin
//! - AC-14.b → cookies::ac14_b_cookie_from_redirect_applies_to_next_hop
//! - AC-14.c → cookies::ac14_c_path_secure_max_age_and_expires_rules
//! - AC-14.d → cookies::ac14_d_user_cookie_header_wins_but_set_cookie_still_stored
//! - AC-14.e → cookies::ac14_e_console_masks_jar_cookie_and_set_cookie
//! - AC-14.f → cookies::ac14_f_cookie_jar_domain_rules_without_dns
//! - AC-15.a → cookies::ac15_a_cookies_list_snapshot_fields
//! - AC-15.b → cookies::ac15_b_c_persistent_cookies_saved_under_data_dir_and_reloaded
//! - AC-15.c → cookies::ac15_b_c_persistent_cookies_saved_under_data_dir_and_reloaded
//! - AC-15.d → cookies::ac15_d_cookie_set_delete_clear
//! - AC-15.e → cookies::ac15_e_stale_revision_leaves_jar_unchanged
//! - AC-15.f → cookies::ac15_f_every_change_bumps_revision_and_emits_event
//! - AC-15.g → cookies::ac15_g_no_data_dir_keeps_jar_in_memory
//! - AC-17.a → network::ac17_a_manual_proxy_with_no_proxy_localhost
//! - AC-17.b → network::ac17_b_no_proxy_matcher
//! - AC-17.c → network::ac17_c_pac_file_and_http_fail_over_to_second_proxy
//! - AC-17.d → network::ac17_d_broken_or_missing_or_endless_pac_is_http_pac
//! - AC-17.e → network::ac17_e_request_proxy_setting_beats_resolver
//! - AC-17.f → network::ac17_f_proxy_basic_auth_connect_and_absolute_form
//! - AC-17.g → network::ac17_g_pac_url_in_workspace_settings_is_extra_and_unused
//! - AC-17.h → network::ac17_h_resolver_from_user_settings_and_injected_resolver_wins
//! - AC-17.j → network::ac17_j_debug_never_prints_proxy_passwords
//! - AC-18.a → network::ac18_a_two_extra_cas_trusted
//! - AC-18.b → network::ac18_b_legacy_ca_cert_path_still_trusted
//! - AC-18.c → network::ac18_c_host_rule_presents_cert_only_for_matching_host
//! - AC-18.d → network::ac18_d_host_matcher
//! - AC-18.e → network::ac18_e_pkcs12_with_passphrase_from_secret_store
//! - AC-18.f → network::ac18_f_tree_cert_beats_host_rule_beats_defaults
//! - AC-18.g → network::ac18_g_redirect_to_host_without_rule_drops_cert
//! - AC-18.h → network::ac18_h_debug_never_prints_client_cert_passphrase
//! - AC-20.a → leaks::ac20_a_detects_each_kind_with_field_and_span
//! - AC-20.b → leaks::ac20_b_no_issue_for_templates_short_tokens_disabled_rows_and_names
//! - AC-20.c → leaks::ac20_c_span_is_utf16
//! - AC-20.d → leaks::ac20_d_send_has_no_plaintext_warning_and_still_sends
//! - AC-20.e → leaks::ac20_e_one_sensitive_list_for_console_examples_and_scanner
//! - AC-20.f → leaks::ac20_f_only_first_mib_of_body_is_scanned
//! - AC-21.a → leaks::ac21_a_extract_to_environment
//! - AC-21.b → leaks::ac21_b_extract_to_globals
//! - AC-21.c → leaks::ac21_c_stale_revision_name_taken_and_bad_span,
//!   leaks::ac21_c_stale_revision_keeps_value_of_existing_secret_row
//! - AC-21.d → leaks::ac21_d_extract_auth_password_field
//! - AC-22.a → layering::ac22_a_layering_with_sendrook_auth
//! - AC-22.b → layering::ac22_b_banned_crates_absent_and_cargo_deny_green
//! - AC-22.d → layering::ac22_d_new_codes_listed_with_en_and_vi_keys
#![allow(clippy::disallowed_methods)]

mod auth;
use crate::support::m3b as common;
mod cookies;
mod layering;
mod leaks;
mod network;
mod oauth2;
mod secrets;
