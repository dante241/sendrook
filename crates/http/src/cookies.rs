//! Cookie jar shared by every hop of a send (RFC 6265 via `cookie_store`).
//!
//! The lock is never held across an `.await`.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use cookie_store::{CookieDomain, CookieExpiration, CookieStore};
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
        Self::with_store(CookieStore::new())
    }

    fn with_store(store: CookieStore) -> Self {
        Self {
            store: Mutex::new(store),
            version: AtomicU64::new(0),
        }
    }

    /// A jar saved by [`CookieJar::to_json`].
    pub fn from_json(s: &str) -> Result<Self, HttpError> {
        cookie_store::serde::json::load(s.as_bytes())
            .map(Self::with_store)
            .map_err(|e| invalid(&format!("cookie jar: {e}")))
    }

    /// Persistent, unexpired cookies only.
    pub fn to_json(&self) -> String {
        let mut out = Vec::new();
        match cookie_store::serde::json::save(&self.lock(), &mut out) {
            Ok(()) => String::from_utf8(out).unwrap_or_else(|_| "[]".to_owned()),
            Err(_) => "[]".to_owned(),
        }
    }

    /// The `Cookie` request header value for `url`, if any cookie applies. `Secure`
    /// cookies go over https only (loopback included). `ws`/`wss` count as `http`/`https`.
    pub fn header_value(&self, url: &Url) -> Option<String> {
        let url = &*crate::http_url(url);
        let https = url.scheme() == "https";
        let store = self.lock();
        let value = store
            .matches(url)
            .into_iter()
            .filter(|c| https || !c.secure().unwrap_or(false))
            .map(|c| format!("{}={}", c.name(), c.value()))
            .collect::<Vec<_>>()
            .join("; ");
        (!value.is_empty()).then_some(value)
    }

    /// Stores the `Set-Cookie` values a response from `url` carried (`ws`/`wss` count as
    /// `http`/`https`).
    pub fn store(&self, url: &Url, set_cookies: &[String]) {
        if set_cookies.is_empty() {
            return;
        }
        let url = &*crate::http_url(url);
        // An IP host only domain-matches itself (RFC 6265 §5.3 step 6), so its cookies are
        // host-only: a `Domain` naming it is ignored, any other `Domain` rejects the cookie.
        let ip_host = matches!(url.host(), Some(url::Host::Ipv4(_) | url::Host::Ipv6(_)))
            .then(|| url.host_str().unwrap_or_default());
        let changed = {
            let mut store = self.lock();
            set_cookies
                .iter()
                .filter(|s| match ip_host {
                    Some(host) => {
                        host_only_on_ip(s, host).is_some_and(|s| store.parse(&s, url).is_ok())
                    }
                    None => store.parse(s, url).is_ok(),
                })
                .count()
        };
        if changed > 0 {
            self.bump();
        }
    }

    pub fn list(&self) -> Vec<CookieRow> {
        self.lock()
            .iter_unexpired()
            .map(|c| CookieRow {
                domain: String::from(&c.domain),
                path: String::from(&c.path),
                name: c.name().to_owned(),
                value: c.value().to_owned(),
                expires: match &c.expires {
                    CookieExpiration::AtUtc(at) => Some(rfc3339(at.unix_timestamp())),
                    CookieExpiration::SessionEnd => None,
                },
                secure: c.secure().unwrap_or(false),
                http_only: c.http_only().unwrap_or(false),
                same_site: c.same_site().map(|s| s.to_string()),
                host_only: matches!(c.domain, CookieDomain::HostOnly(_)),
                persistent: c.is_persistent(),
            })
            .collect()
    }

    /// Adds or replaces the cookie `row` describes; an already expired row removes it.
    pub fn insert(&self, row: CookieRow) -> Result<(), HttpError> {
        let bad = |s: &str| s.is_empty() || s.contains([';', ',', '\r', '\n', '\0']);
        if bad(&row.name) || row.name.contains('=') || bad(&row.domain) || bad(&row.path) {
            return Err(invalid("cookie name, domain and path are required"));
        }
        if row.value.contains([';', '\r', '\n', '\0']) {
            return Err(invalid("cookie value contains ';' or a control character"));
        }
        let domain = row.domain.trim_start_matches('.');
        let scheme = if row.secure { "https" } else { "http" };
        let url = Url::parse(&format!("{scheme}://{domain}{}", row.path))
            .map_err(|e| invalid(&format!("cookie domain or path: {e}")))?;
        let mut set_cookie = format!("{}={}; Path={}", row.name, row.value, row.path);
        if !row.host_only {
            set_cookie.push_str(&format!("; Domain={domain}"));
        }
        if row.secure {
            set_cookie.push_str("; Secure");
        }
        if row.http_only {
            set_cookie.push_str("; HttpOnly");
        }
        if let Some(same_site) = &row.same_site {
            set_cookie.push_str(&format!("; SameSite={same_site}"));
        }
        if let Some(expires) = &row.expires {
            let at = parse_rfc3339(expires)
                .ok_or_else(|| invalid("cookie expiry is not an RFC 3339 date"))?;
            set_cookie.push_str(&format!("; Max-Age={}", (at - now_secs()).max(0)));
        }
        match self.lock().parse(&set_cookie, &url) {
            Ok(_) | Err(cookie_store::CookieError::Expired) => {}
            Err(e) => return Err(invalid(&format!("cookie: {e}"))),
        }
        self.bump();
        Ok(())
    }

    /// Whether a cookie was removed.
    pub fn remove(&self, domain: &str, path: &str, name: &str) -> bool {
        let removed = self.lock().remove(domain, path, name).is_some();
        if removed {
            self.bump();
        }
        removed
    }

    /// Removes every cookie, or only those of `domain`.
    pub fn clear(&self, domain: Option<&str>) {
        {
            let mut store = self.lock();
            match domain {
                None => store.clear(),
                Some(domain) => {
                    let keys: Vec<(String, String, String)> = store
                        .iter_any()
                        .filter(|c| String::from(&c.domain) == domain)
                        .map(|c| {
                            (
                                String::from(&c.domain),
                                String::from(&c.path),
                                c.name().to_owned(),
                            )
                        })
                        .collect();
                    for (d, p, n) in keys {
                        store.remove(&d, &p, &n);
                    }
                }
            }
        }
        self.bump();
    }

    /// Incremented on every change.
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    fn bump(&self) {
        self.version.fetch_add(1, Ordering::AcqRel);
    }

    fn lock(&self) -> MutexGuard<'_, CookieStore> {
        self.store.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Only the cookie count: values are secrets.
impl fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieJar")
            .field("cookies", &self.lock().iter_any().count())
            .finish()
    }
}

/// `set_cookie` from IP host `host` without its `Domain` attributes, or `None` when one
/// names another host. An empty `Domain` is ignored (RFC 6265 §5.2.3).
fn host_only_on_ip(set_cookie: &str, host: &str) -> Option<String> {
    let bare = |s: &str| {
        s.trim()
            .trim_start_matches('.')
            .trim_start_matches('[')
            .trim_end_matches(']')
            .to_ascii_lowercase()
    };
    let mut kept = Vec::new();
    for (i, attr) in set_cookie.split(';').enumerate() {
        match attr.split_once('=') {
            Some((name, value)) if i > 0 && name.trim().eq_ignore_ascii_case("domain") => {
                if !value.trim().is_empty() && bare(value) != bare(host) {
                    return None;
                }
            }
            _ => kept.push(attr),
        }
    }
    Some(kept.join(";"))
}

fn invalid(reason: &str) -> HttpError {
    HttpError::InvalidRequest {
        reason: reason.to_owned(),
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// `YYYY-MM-DDTHH:MM:SSZ` for seconds since the Unix epoch.
fn rfc3339(secs: i64) -> String {
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil-from-days (H. Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

/// Seconds since the Unix epoch of an RFC 3339 date-time (`Z` or `±HH:MM` offset;
/// fractional seconds ignored).
fn parse_rfc3339(s: &str) -> Option<i64> {
    let num = |range: std::ops::Range<usize>| s.get(range)?.parse::<i64>().ok();
    let b = s.as_bytes();
    if b.len() < 20 || b[4] != b'-' || b[7] != b'-' || !matches!(b[10], b'T' | b't' | b' ') {
        return None;
    }
    let (y, m, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (hh, mm, ss) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let mut rest = &s[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        rest = frac.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let oh = rest.get(1..3)?.parse::<i64>().ok()?;
            let om = rest.get(4..6)?.parse::<i64>().ok()?;
            sign * (oh * 3_600 + om * 60)
        }
    };
    // Days-from-civil (H. Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3_600 + mm * 60 + ss - offset)
}
