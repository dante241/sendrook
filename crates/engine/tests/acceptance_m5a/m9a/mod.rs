//! OpenAPI spec design acceptance of the engine, black-box through the public API
//! (`sendrook_model`, `sendrook_workspace`, `sendrook_spec`, `sendrook_import::openapi`,
//! `Engine::spec_*`) on the temp workspaces and scenario S of `support.rs`.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m9a::`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-01.a–e | `codes::ac01_*` (AC-01.f: `sendrook-app` bindings) |
//! | AC-02.a–d | `link::ac02_*` |
//! | AC-03.a–j | `store::ac03_*` |
//! | AC-04.a–i | `store::ac04_*` |
//! | AC-04.j | `stale::ac04_j_*` |
//! | AC-05.a–f | `watch::ac05_*` |
//! | AC-06.a–h, AC-07.a–f | `lint::ac06_*`, `lint::ac07_*` |
//! | AC-08.a–s | `rules::ac08_*` |
//! | AC-09.a–e | `refs::ac09_*` (AC-09.f: `sendrook-import` `m9a::resolver`) |
//! | AC-11.a–g | `positions::ac11_*` |
//! | AC-12.b | `lint::ac12_b_*` (AC-12.a: `--release` gate only) |
//! | AC-12.c | `store::ac12_c_*` |
//! | AC-13.a–f | `doc::ac13_*` |
//! | AC-14.a–h | `generate::ac14_*` |
//! | AC-15.a–i, AC-16.a–d, AC-17.a–d, AC-18.a–d | `sync::ac15_*` … `sync::ac18_*` |
//! | AC-19.a–g | `sync_guards::ac19_*` |
//! | AC-20.a–f | `undo::ac20_*` |
//! | AC-21.a–d | `stale::ac21_*` |
//! | Codes | `codes::codes_*` |

mod codes;
mod doc;
mod generate;
mod link;
mod lint;
mod positions;
mod refs;
mod rules;
mod stale;
mod store;
mod support;
mod sync;
mod sync_guards;
mod undo;
mod watch;
