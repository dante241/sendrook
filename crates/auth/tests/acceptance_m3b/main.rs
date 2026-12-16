#![cfg(feature = "acceptance")]
//! Acceptance suite of phase M3B (auth-net) for the pure `sendrook-auth` crate:
//! RFC/AWS vectors checked black-box through the public API, signatures verified
//! independently with `ring`. Run: `cargo test -p sendrook-auth --features acceptance
//! --test acceptance_m3b`.
//!
//! Clause → test
//! - AC-12.a → purity::ac12_a_auth_crate_has_no_io_or_banned_dependencies
//! - AC-12.b → basic_digest::ac12_b_digest_rfc7616_md5_and_sha256_vectors,
//!   basic_digest::ac12_b_digest_rfc2617_md5_example
//! - AC-12.c → basic_digest::ac12_c_parser_picks_digest_prefers_qop_auth,
//!   ac12_c_quoted_string_escapes_are_decoded, ac12_c_stale_and_algorithm_parsed,
//!   ac12_c_missing_nonce_is_challenge_invalid
//! - AC-12.d → sigv4::ac12_d_get_vanilla, ac12_d_get_vanilla_query_order_key_case,
//!   ac12_d_post_x_www_form_urlencoded, ac12_d_get_utf8, ac12_d_get_space,
//!   ac12_d_post_sts_token_session_token_header, ac12_d_query_placement_carries_signature,
//!   ac12_d_s3_single_encodes_path_and_signs_content_sha256
//! - AC-12.e → jwt::ac12_e_rfc7515_a1_key_fixture_reproduces_rfc_signature,
//!   ac12_e_hs256_rfc7515_a1_verifies_with_rfc_key_and_adds_iat, ac12_e_existing_iat_is_kept,
//!   ac12_e_hs384_hs512_verify, ac12_e_rs256_rs384_rs512_rfc7515_a2_key_verify,
//!   ac12_e_es256_es384_verify, ac12_e_es256_key_generated_in_test_verifies,
//!   ac12_e_sec1_ec_key_is_key_invalid, ac12_e_non_object_claims_are_claims_invalid
//! - AC-12.f → oauth::ac12_f_rfc5849_base_string_and_hmac_sha1_signature,
//!   ac12_f_sign_header_signature_matches_its_own_base_string, ac12_f_query_and_body_placement,
//!   ac12_f_plaintext_is_encoded_secrets_joined
//! - AC-12.g → oauth::ac12_g_pkce_rfc7636_appendix_b,
//!   ac12_g_verifier_from_entropy_is_43_to_128_unreserved
//! - AC-12.h → oauth::ac12_h_parse_token_response_expires_at_from_injected_now,
//!   ac12_h_error_body_is_error_and_description, ac12_h_poll_outcomes,
//!   ac12_h_parse_callback_checks_state
//! - AC-12.i → basic_digest::ac12_i_basic_ascii_and_utf8_username
#![allow(clippy::disallowed_methods)]

mod basic_digest;
mod common;
mod jwt;
mod oauth;
mod purity;
mod sigv4;
