//! `load_*` commands of the LoadTest window over IPC against a local server.
//!
//! Clause map: AC-02.e, AC-02.f, AC-05.f → `check`; AC-09.a–f → `start`; AC-10.a–e →
//! `export`. Fixtures (workspace `load-api`, LoadTest window) → `fixture`.

#[path = "../acceptance_m5a/m6b/server.rs"]
mod m6b_server;

mod check;
mod export;
mod fixture;
mod start;
