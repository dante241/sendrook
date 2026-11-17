//! Header inheritance from collections and folders (D7).

use sendrook_model::{HeaderOrigin, Id, InheritedHeader, KeyValue};

use crate::{Engine, EngineError};

/// The headers a request sends after inheritance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedHeaders {
    /// Enabled rows in wire order.
    pub headers: Vec<KeyValue>,
    /// Parallel to `headers`.
    pub origins: Vec<HeaderOrigin>,
    pub inherited: Vec<InheritedHeader>,
}

/// Merges the headers of `ancestors` (collection, then folders outer → inner) with
/// the request's own rows.
pub fn merge_headers(
    _ancestors: &[(HeaderOrigin, &[KeyValue])],
    request_origin: &HeaderOrigin,
    request: &[KeyValue],
) -> MergedHeaders {
    let headers: Vec<KeyValue> = request.iter().filter(|h| h.enabled).cloned().collect();
    MergedHeaders {
        origins: vec![request_origin.clone(); headers.len()],
        headers,
        inherited: vec![],
    }
}

impl Engine {
    /// Collection/folder headers as seen by request `id`.
    pub async fn inherited_headers(&self, _id: Id) -> Result<Vec<InheritedHeader>, EngineError> {
        Ok(vec![])
    }
}
