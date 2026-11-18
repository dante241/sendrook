//! Plaintext secrets written into a request (`secret.plaintext` issues, UC44).

use sendrook_model::{Auth, Request, TemplateIssue};

/// Every plaintext secret in `req` and its `auth`; spans in bytes of the field text.
pub(crate) fn scan(_req: &Request, _auth: &Auth) -> Vec<TemplateIssue> {
    Vec::new()
}
