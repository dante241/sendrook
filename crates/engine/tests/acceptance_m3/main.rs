#![cfg(feature = "acceptance")]
//! Acceptance suite for phase M3 (env-vars): environments and variables on disk,
//! precedence, interpolation, dynamic values, inherited headers, request chaining,
//! `.env`/prompt sources and secrecy — black-box over the public APIs of model,
//! template, workspace and engine, against localhost servers and temp workspaces.
//! Tests are named after the acceptance clause code (`acNN_x_…`).
#![allow(clippy::disallowed_methods)]

mod chain;
use crate::support::m3b::m3 as common;
mod config;
mod headers;
mod interpolate;
mod layering;
mod precedence;
mod ship_core;
mod sources;
mod storage;
