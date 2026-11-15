//! `Set-Cookie` header values.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CookieInfo {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub expires: Option<String>,
    pub max_age: Option<i64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Option<String>,
}

/// `None` when `v` has no `name=value` pair. Unknown attributes are ignored.
pub fn parse_set_cookie(v: &str) -> Option<CookieInfo> {
    let mut parts = v.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let mut cookie = CookieInfo {
        name: name.trim().to_string(),
        value: value.trim().to_string(),
        domain: None,
        path: None,
        expires: None,
        max_age: None,
        secure: false,
        http_only: false,
        same_site: None,
    };
    for attr in parts {
        let (key, val) = attr.split_once('=').unwrap_or((attr, ""));
        let val = val.trim().to_string();
        match key.trim().to_ascii_lowercase().as_str() {
            "domain" => cookie.domain = Some(val),
            "path" => cookie.path = Some(val),
            "expires" => cookie.expires = Some(val),
            "max-age" => cookie.max_age = val.parse().ok(),
            "secure" => cookie.secure = true,
            "httponly" => cookie.http_only = true,
            "samesite" => cookie.same_site = Some(val),
            _ => {}
        }
    }
    Some(cookie)
}
