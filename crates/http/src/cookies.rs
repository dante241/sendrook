//! Cookie jar shared by every hop of a send (RFC 6265 via `cookie_store`).
//!
//! Surface frozen in M3B T3; reading/storing cookies lands with the per-hop jar (T7).
//! The lock is never held across an `.await`.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use cookie_store::CookieStore;
use sendrook_model::CookieRow;
use url::Url;

use crate::HttpError;

pub struct CookieJar {
    store: Mutex<CookieStore>,
    version: AtomicU64,
}

impl Default for CookieJar {
    fn default() -> Self {
        Self::new()
    }
}

impl CookieJar {
    pub fn new() -> Self {
        Self {
            store: Mutex::new(CookieStore::new()),
            version: AtomicU64::new(0),
        }
    }

    /// A jar saved by [`CookieJar::to_json`].
    pub fn from_json(_s: &str) -> Result<Self, HttpError> {
        Ok(Self::new())
    }

    /// Persistent, unexpired cookies only.
    pub fn to_json(&self) -> String {
        "[]".to_owned()
    }

    /// The `Cookie` request header value for `url`, if any cookie applies.
    pub fn header_value(&self, _url: &Url) -> Option<String> {
        None
    }

    /// Stores the `Set-Cookie` values a response from `url` carried.
    pub fn store(&self, _url: &Url, _set_cookies: &[String]) {}

    pub fn list(&self) -> Vec<CookieRow> {
        Vec::new()
    }

    pub fn insert(&self, _row: CookieRow) -> Result<(), HttpError> {
        Ok(())
    }

    /// Whether a cookie was removed.
    pub fn remove(&self, _domain: &str, _path: &str, _name: &str) -> bool {
        false
    }

    /// Removes every cookie, or only those of `domain`.
    pub fn clear(&self, _domain: Option<&str>) {}

    /// Incremented on every change.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    fn lock(&self) -> MutexGuard<'_, CookieStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Only the cookie count: values are secrets (AR-72).
impl fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieJar")
            .field("cookies", &self.lock().iter_any().count())
            .finish()
    }
}
