//! Header inheritance from collections and folders (D7).

use sendrook_model::{HeaderOrigin, Id, InheritedHeader, InheritedState, KeyValue};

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
///
/// Names compare case-insensitively. A row of a lower level (enabled or not)
/// hides every same-name row above it: an enabled one replaces them, a disabled
/// one is a tombstone. Wire order: live ancestor rows in ancestor order, then the
/// request's enabled rows.
pub fn merge_headers(
    ancestors: &[(HeaderOrigin, &[KeyValue])],
    request_origin: &HeaderOrigin,
    request: &[KeyValue],
) -> MergedHeaders {
    let levels: Vec<&[KeyValue]> = ancestors
        .iter()
        .map(|(_, rows)| *rows)
        .chain([request])
        .collect();
    let mut out = MergedHeaders {
        headers: vec![],
        origins: vec![],
        inherited: vec![],
    };
    for (level, (origin, rows)) in ancestors.iter().enumerate() {
        for row in rows.iter().filter(|r| r.enabled) {
            let same = |r: &KeyValue| r.key.eq_ignore_ascii_case(&row.key);
            // The innermost lower level naming this header decides its fate.
            let state = match levels[level + 1..]
                .iter()
                .rev()
                .find(|rows| rows.iter().any(same))
            {
                None => InheritedState::Active,
                Some(rows) if rows.iter().any(|r| r.enabled && same(r)) => {
                    InheritedState::Overridden
                }
                Some(_) => InheritedState::Suppressed,
            };
            if state == InheritedState::Active {
                out.headers.push(row.clone());
                out.origins.push(origin.clone());
            }
            out.inherited.push(InheritedHeader {
                name: row.key.clone(),
                value: row.value.clone(),
                origin: origin.clone(),
                state,
            });
        }
    }
    for row in request.iter().filter(|r| r.enabled) {
        out.headers.push(row.clone());
        out.origins.push(request_origin.clone());
    }
    out
}

impl Engine {
    /// Collection/folder headers as seen by request `id`.
    pub async fn inherited_headers(&self, id: Id) -> Result<Vec<InheritedHeader>, EngineError> {
        let s = self.session().await?;
        Ok(crate::vars::merged_headers(&s, id)?.inherited)
    }
}
