//! The one list of sensitive header and query parameter names (D6): the console
//! masks their values, saved examples drop those response headers and the
//! plaintext secret scanner reports them.

/// Header names (any case) whose values are secrets.
pub(crate) const HEADERS: [&str; 7] = [
    "authorization",
    "proxy-authorization",
    "cookie",
    "set-cookie",
    "x-api-key",
    "api-key",
    "x-amz-security-token",
];

/// Query parameter names (any case) whose values are secrets.
pub(crate) const QUERY: [&str; 10] = [
    "token",
    "access_token",
    "refresh_token",
    "api_key",
    "apikey",
    "password",
    "client_secret",
    "x-amz-security-token",
    "x-amz-signature",
    "x-amz-credential",
];
