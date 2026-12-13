//! GraphQL schema introspection of a request's endpoint, cached per workspace session.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use sendrook_model::{GraphqlSchemaInfo, Id, RequestKind, SendContext};

use crate::{Engine, EngineError};

/// Request id, resolved URL and environment id of a fetched schema.
type SchemaKey = (Id, String, Option<Id>);

/// Fetched schemas of the open workspace.
#[derive(Default)]
pub(crate) struct SchemaCache {
    entries: Mutex<HashMap<SchemaKey, GraphqlSchemaInfo>>,
}

impl SchemaCache {
    /// Drops every schema (another workspace was opened).
    pub(crate) fn clear(&self) {
        self.entries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }
}

impl Engine {
    /// The schema of request `id`'s endpoint; `refresh` fetches it again.
    pub async fn graphql_schema(
        &self,
        _id: Id,
        _ctx: SendContext,
        _refresh: bool,
    ) -> Result<GraphqlSchemaInfo, EngineError> {
        Err(EngineError::SendKindUnsupported {
            kind: RequestKind::Graphql,
        })
    }
}
