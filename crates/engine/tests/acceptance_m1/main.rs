//! Phase acceptance suite for the desktop core: one test per acceptance clause,
//! named after the clause code (`acNN_x_…`). Black-box over the public APIs of
//! model, import, i18n, http, workspace and engine. Local servers only.
//! Perf budgets assume `--release` (override with `SENDROOK_PERF_BUDGET_MS`).
#![allow(clippy::disallowed_methods)]

mod common;
mod engine;
mod http;
mod i18n;
mod import;
mod layering;
mod model;
mod perf;
mod workspace;
