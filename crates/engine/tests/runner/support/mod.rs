//! Shared fixtures of the runner tests.

pub mod data_scope;
pub mod load;
pub mod load_report;
pub mod report;
pub mod run;
/// The `shop-api` workspace and its recording server, shared with the acceptance suite.
#[path = "../../acceptance_m5a/m5b/support.rs"]
pub mod shop;

// The shared `shop` fixture reads its builders from `crate::support`.
pub use data_scope::*;
