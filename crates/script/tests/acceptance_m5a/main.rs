#![cfg(feature = "acceptance")]
//! Acceptance suite of `sendrook-script` through its public API (`run`, `Pool`, `Limits`,
//! `ScriptJob`, `Host`): crate layering, isolation, the pool, limits and the sandbox,
//! and the `pm.*` API. Jobs are built in `support.rs`; `pm.sendRequest` goes to a
//! recording in-process `Host`, nothing touches the network.
//!
//! Run: `cargo test -p sendrook-script --features acceptance --test acceptance_m5a`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-04.a | `runtime::ac04_a_script_crate_depends_only_on_model_and_only_engine_depends_on_it` |
//! | AC-04.b | `runtime::ac04_b_rquickjs_is_a_workspace_dependency_without_parallel` |
//! | AC-04.c | `runtime::ac04_c_jobs_do_not_share_globals` |
//! | AC-04.d | `runtime::ac04_d_pool_runs_at_most_its_thread_count` |
//! | AC-05.a–g | `runtime::ac05_*` |
//! | AC-06.a–g | `pm::ac06_*` |
//! | AC-07.e | `pm::ac07_e_assigning_request_url_after_the_response_is_harmless` |
//! | AC-08.a–h | `pm::ac08_*` |
//! | AC-12.d | `pm::ac12_d_send_request_takes_a_postman_request_object` |
#![allow(clippy::disallowed_methods)]

mod m5b;
mod pm;
mod runtime;
mod support;
