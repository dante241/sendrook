//! OS seams of Sendrook: per-OS implementations that the composition roots (the app
//! and the CLI) build and hand to the libraries.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod protocols;
pub mod secrets;
pub mod shell;

pub use sendrook_storage::{SecretStore, SecretStores, UnavailableStore};
