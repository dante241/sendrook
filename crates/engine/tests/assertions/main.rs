//! No-code assertions of a request, checked after the send through the public engine API.
//! Own module tree: a topic with a checks server and several modules sharing `support`.
//!
//! Run: `cargo test -p sendrook-engine --test it assertions::` (one topic: append `<module>::`).
//!
//! Clause map: AC-02.a-f, AC-03.a-h, AC-08.c/d → `eval` · AC-04.a-f, AC-05.a-e → `pipeline`
//! · AC-06.a-e → `schema` · AC-07.a-i → `openapi`.

mod spec_support;
mod support;

mod eval;
mod openapi;
mod pipeline;
mod schema;
