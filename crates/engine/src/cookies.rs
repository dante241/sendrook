//! The cookie jar of the open workspace: what sends use, persistence, and the
//! calls that list and edit it.

use std::sync::Arc;

use sendrook_http::CookieJar;
use sendrook_model::{CookieRow, CookieSnapshot};

use crate::{Engine, EngineError, not_implemented};

/// The jar sends of `engine` use; `None` = no cookies sent or stored.
pub(crate) fn jar(_engine: &Engine) -> Option<Arc<CookieJar>> {
    None
}

/// Runs right after the transport returns (success or failure): persists `jar`
/// and announces a change.
pub(crate) fn after_send(_engine: &Engine, _jar: Option<&Arc<CookieJar>>) {}

impl Engine {
    /// Every cookie of the jar.
    pub async fn cookies_list(&self) -> Result<CookieSnapshot, EngineError> {
        Err(not_implemented())
    }

    /// Adds or replaces cookie `row` when `expected_revision` is current.
    pub async fn cookie_set(
        &self,
        _row: CookieRow,
        _expected_revision: u64,
    ) -> Result<CookieSnapshot, EngineError> {
        Err(not_implemented())
    }

    /// Removes one cookie when `expected_revision` is current.
    pub async fn cookie_delete(
        &self,
        _domain: String,
        _path: String,
        _name: String,
        _expected_revision: u64,
    ) -> Result<CookieSnapshot, EngineError> {
        Err(not_implemented())
    }

    /// Removes the cookies of `domain` (all when `None`) when `expected_revision` is current.
    pub async fn cookies_clear(
        &self,
        _domain: Option<String>,
        _expected_revision: u64,
    ) -> Result<CookieSnapshot, EngineError> {
        Err(not_implemented())
    }

    /// Replaces the jar with the cookie_store JSON `json` (CLI cookie jar file).
    pub fn cookies_import_json(&self, _json: String) -> Result<(), EngineError> {
        Err(not_implemented())
    }

    /// The unexpired persistent cookies as cookie_store JSON (CLI cookie jar file).
    pub fn cookies_export_json(&self) -> Result<String, EngineError> {
        Err(not_implemented())
    }
}
