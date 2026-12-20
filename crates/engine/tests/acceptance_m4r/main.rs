#![cfg(feature = "acceptance")]
//! M4R acceptance suite (engine): Trash + Undo for requests, folders, environments and
//! examples through the `TrashBin` port; the new optional model fields (`color`,
//! `ctrl`, `default_env`, `onboarding_seen`); recent-workspace management through
//! `WorkspaceRegistry`. Written from the M4R spec only; clause → test map in `CLAUSES.md`.
//! Every bin is a fake (no OS Trash), every secret store is in memory, every settings
//! file is temporary.
//!
//! Run: `cargo test -p sendrook-engine --features acceptance --test acceptance m4r::`.
#![allow(clippy::disallowed_methods)]

mod codes;
mod common;
mod layering;
mod model;
mod trash;
mod workspaces;
