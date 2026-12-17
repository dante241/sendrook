//! The localhost HTTP listener: Host, Origin, Bearer and size checks in front of the
//! dispatcher.
#![expect(
    unused_variables,
    dead_code,
    reason = "skeleton until its module is implemented"
)]

use std::sync::Arc;

use sendrook_mcp::server::Dispatcher;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

/// Accepts connections on `listener` until `cancel` fires.
pub(crate) async fn serve(
    listener: TcpListener,
    dispatcher: Arc<Dispatcher>,
    token: String,
    cancel: CancellationToken,
) {
    todo!()
}

#[cfg(test)]
mod tests;
