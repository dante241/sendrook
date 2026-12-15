//! Source control acceptance of the engine, black-box through the public API
//! (`sendrook_model` Git DTOs, `sendrook_git::{Repo, Cli, GitError}`, `Engine::git_*`,
//! `subscribe_git`, `subscribe`) on repositories built with the git command line and on
//! scenarios G and C of `support.rs` (isolated Git config, identity `Ada`).
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m10::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–d | `model::ac01_*` |
//! | AC-03.a–f | `git_lib::ac03_*` |
//! | AC-04.a–d | `git_lib::ac04_*` |
//! | AC-05.a–d | `git_lib::ac05_*` |
//! | AC-06.a–c | `git_lib::ac06_*` |
//! | AC-07.a–g | `git_lib::ac07_*` (a, f: Unix) |
//! | AC-08.b | `status::ac08_b_open_shows_our_side_of_a_conflicted_request_with_a_warning` |
//! | AC-09.a–c | `status::ac09_*` |
//! | AC-10.a–g | `status::ac10_*` |
//! | AC-11.a–e | `status::ac11_*` |
//! | AC-18.a–b | `status::ac18_*` |
//! | AC-12.a–d | `ops::ac12_*` |
//! | AC-13.a–d | `ops::ac13_*` |
//! | AC-14.a–d, f, g | `sync::ac14_*` (d hanging server: Unix) |
//! | AC-15.a–b | `sync::ac15_a_b_*` |
//! | AC-29.a–b | `sync::ac29_a_b_*` |
//! | AC-16.a–e | `conflict::ac16_*` |
//! | AC-17.a–g | `conflict::ac17_*` |

mod conflict;
mod git_lib;
mod model;
mod ops;
mod status;
mod support;
mod sync;
