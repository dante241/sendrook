//! `sendrook send` of a gRPC or MCP request: one call, printed as text or as a
//! `sendrook.grpc/1` / `sendrook.mcp/1` document.

use std::collections::BTreeMap;
use std::io::{self, Write};

use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_model::{Id, RequestKind, SendContext};
use sendrook_report as report;

use crate::{Failure, print_warnings};

/// Calls request `id` of kind `kind` (gRPC or MCP) once. Exit 1 on a status other
/// than OK, a tool result with `isError`, or an error before the result.
pub(crate) fn send(
    t: &Translator,
    engine: &Engine,
    id: Id,
    kind: RequestKind,
    ctx: SendContext,
    cancel: CancellationToken,
    json: bool,
) -> Result<(), Failure> {
    let ok = if kind == RequestKind::Grpc {
        let reply = engine.grpc_call_blocking(id, ctx, cancel.clone());
        let reply = reply.map_err(|e| failed(json, report::GRPC_SCHEMA, &cancel, e))?;
        let status = &reply.status;
        if json {
            write_out(&format!("{}\n", report::grpc_json(&reply)))?;
        } else {
            print_warnings(t, &reply.handshake.warnings);
            write_out(&report::grpc_text(&reply))?;
            if status.code != 0 && !status.message.is_empty() {
                let args = BTreeMap::from([("message".to_owned(), status.message.clone())]);
                eprintln!("{}", t.message("cli-grpc-status-message", &args));
            }
        }
        status.code == 0
    } else {
        let once = engine.mcp_once_blocking(id, ctx, cancel.clone());
        let once = once.map_err(|e| failed(json, report::MCP_SCHEMA, &cancel, e))?;
        if json {
            write_out(&format!("{}\n", report::mcp_json(&once)))?;
        } else {
            write_out(&report::mcp_text(&once))?;
        }
        !once.result.is_error
    };
    if ok { Ok(()) } else { Err(Failure::Reported) }
}

/// The failure of a call: a Ctrl-C cancel, or `error`, with `--format json` printed as
/// a `schema` document holding it.
fn failed(json: bool, schema: &str, cancel: &CancellationToken, error: EngineError) -> Failure {
    if cancel.is_cancelled() {
        return Failure::Cancelled;
    }
    if !json {
        return Failure::Engine(error);
    }
    let doc = report::call_error_json(schema, &error);
    match write_out(&format!("{doc}\n")) {
        Ok(()) => Failure::Reported,
        Err(_) => Failure::Engine(error),
    }
}

fn write_out(text: &str) -> Result<(), Failure> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|e| Failure::Output(e.into()))
}
