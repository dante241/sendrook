//! gRPC requests: services, message skeletons, one-shot calls (CLI) and live sessions.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use prost_reflect::DescriptorPool;
use sendrook_model::{
    GrpcServices, GrpcStatus, Id, RequestKind, SendContext, SessionEvent, SessionHandshake,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::{Engine, EngineError, SessionHandle};

/// Descriptor pools of the gRPC requests of the open workspace.
#[derive(Default)]
pub(crate) struct PoolCache {
    pools: Mutex<HashMap<Id, DescriptorPool>>,
}

impl PoolCache {
    /// Drops every pool (another workspace was opened).
    pub(crate) fn clear(&self) {
        (self.pools.lock().unwrap_or_else(PoisonError::into_inner)).clear();
    }
}

/// The outcome of a one-shot call ([`Engine::grpc_call`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrpcReply {
    pub handshake: SessionHandshake,
    /// Each received message as one-line JSON.
    pub messages: Vec<String>,
    pub status: GrpcStatus,
    pub elapsed_ms: u64,
}

fn unsupported() -> EngineError {
    EngineError::SendKindUnsupported {
        kind: RequestKind::Grpc,
    }
}

impl Engine {
    /// The services of request `id`'s server or `.proto` files, cached unless `refresh`.
    pub async fn grpc_services(
        &self,
        _id: Id,
        _ctx: &SendContext,
        _refresh: bool,
    ) -> Result<GrpcServices, EngineError> {
        Err(unsupported())
    }

    /// Example JSON message of the input type of `method` (`pkg.Service/Method`).
    pub async fn grpc_skeleton(
        &self,
        _id: Id,
        _ctx: &SendContext,
        _method: &str,
    ) -> Result<String, EngineError> {
        Err(unsupported())
    }

    /// Calls request `id` once and waits for its final status.
    pub async fn grpc_call(
        &self,
        _id: Id,
        _ctx: SendContext,
        _cancel: CancellationToken,
    ) -> Result<GrpcReply, EngineError> {
        Err(unsupported())
    }
}

/// Opens the live call of gRPC request `id` in tab `tab`.
pub(crate) async fn open(
    _engine: &Engine,
    _tab: &str,
    _id: Id,
    _ctx: SendContext,
    _events: mpsc::Sender<SessionEvent>,
    _cancel: CancellationToken,
) -> Result<SessionHandle, EngineError> {
    Err(unsupported())
}
