//! Responses kept per tab, read by the UI in pages.

use std::path::Path;

use sendrook_model::{SearchHit, SearchQuery, TextMode, TextPage};

use crate::{Engine, EngineError};

/// The last response of each tab; owns its spilled body files.
#[derive(Debug, Default)]
pub(crate) struct ResponseStore {}

impl Engine {
    pub async fn response_text(
        &self,
        _tab: &str,
        _mode: TextMode,
        _start: u64,
        _count: u32,
    ) -> Result<TextPage, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// At most 1 MiB per call.
    pub async fn response_bytes(
        &self,
        _tab: &str,
        _offset: u64,
        _len: u32,
    ) -> Result<Vec<u8>, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// At most 10 000 hits.
    pub async fn response_search(
        &self,
        _tab: &str,
        _q: SearchQuery,
    ) -> Result<Vec<SearchHit>, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Copies the body to `dest`; returns the bytes written.
    pub async fn save_response_body(&self, _tab: &str, _dest: &Path) -> Result<u64, EngineError> {
        Err(EngineError::Unimplemented)
    }

    /// Forgets the response of `tab` and deletes its spilled files.
    pub fn close_response(&self, _tab: &str) {}
}
