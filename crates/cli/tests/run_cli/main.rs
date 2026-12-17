//! `sendrook run`, black-box through the binary: targets and flags, the human output,
//! the exit codes and the report files. Fixture (`support.rs`): the `shop-api` workspace
//! and recording server of the CLI acceptance suite, reused as is.
//!
//! Clause map: AC-07.e, AC-15.e/f, AC-16.a-i, AC-21.c → `run` · AC-17.a-f → `exit` ·
//! AC-18.h, AC-19.b-f, AC-19.h → `reports` · AC-11.a-c, e (assertion rows) → `assertions`
//! · M5C AC-15.d (unwritable report) → `report_io`.
#![allow(clippy::disallowed_methods)]

mod action;
mod assertions;
mod dialect_send;
mod exit;
mod html;
mod load;
mod m8b_send;
mod mcp;
mod mock;
mod report_io;
mod reports;
mod rpc_send;
mod run;
mod support;
