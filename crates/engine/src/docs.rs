//! Markdown descriptions of items and the docs pages of a collection.

use sendrook_model::{DescriptionView, DocsPage, Id};

use crate::{Engine, EngineError};

impl Engine {
    pub async fn item_description(&self, id: Id) -> Result<DescriptionView, EngineError> {
        let _ = id;
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Writes the description of item `id` now; the last write wins.
    pub async fn item_set_description(
        &self,
        id: Id,
        value: String,
    ) -> Result<DescriptionView, EngineError> {
        let _ = (id, value);
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Up to `count` entries of collection `id` in tree order, from `cursor`.
    pub async fn collection_docs(
        &self,
        id: Id,
        cursor: Option<u64>,
        count: u32,
    ) -> Result<DocsPage, EngineError> {
        let _ = (id, cursor, count);
        Err(EngineError::Internal("not implemented".into()))
    }
}
