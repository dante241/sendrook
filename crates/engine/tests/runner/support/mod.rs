//! Shared fixtures of the runner tests.

pub mod data_scope;
pub mod load;
/// The `load-api` fixture of the load suite, shared with the acceptance suite.
#[allow(unused_imports)]
#[path = "../../acceptance_m5a/m6a/support.rs"]
pub mod load_fx;
pub mod load_report;
/// The mock server workspaces, scenario E, raw HTTP client and port checks, shared with
/// the acceptance suite.
#[cfg(feature = "fixture")]
#[allow(unused_imports)]
#[path = "../../acceptance_m5a/m9b/support.rs"]
pub mod mock;
pub mod ops;
pub mod report;
/// The report literals `shop`, `spike`, `empty`, shared with the acceptance suite.
#[path = "../../acceptance_m5a/m6a/reports.rs"]
pub mod reports;
pub mod run;
/// The `shop-api` workspace and its recording server, shared with the acceptance suite.
#[path = "../../acceptance_m5a/m5b/support.rs"]
pub mod shop;

// The shared `shop` fixture reads its builders from `crate::support`.
pub use data_scope::*;
