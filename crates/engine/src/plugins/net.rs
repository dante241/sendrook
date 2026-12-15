//! `http` host requests of a plugin: checked against its grants, sent like
//! `pm.sendRequest`, with a console entry of their own.
#![expect(dead_code, reason = "plugin network requests (M11B T10)")]

use super::call::HostCtx;
use crate::{CancellationToken, Engine};

/// Answers an `http` request (`{"method", "url", "headers", "body"?}`) with
/// `{"ok": …}` or `{"error": {"code", "message"}}`.
pub(crate) async fn http(
    engine: &Engine,
    ctx: &mut HostCtx,
    req: &[u8],
    cancel: &CancellationToken,
) -> Vec<u8> {
    let _ = (engine, req, cancel);
    super::vars::denied(ctx, "network")
}
