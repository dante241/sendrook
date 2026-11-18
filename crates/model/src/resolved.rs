use crate::{EffectiveSettings, HeaderOrigin, RawLang, WireAuth};
use std::path::PathBuf;

/// A request with inheritance, variables and disabled rows already applied; ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRequest {
    pub method: String,
    /// Without `params`.
    pub url: String,
    /// Enabled only.
    pub params: Vec<(String, String)>,
    /// Enabled only: inherited container rows first, then the request's, user order.
    pub headers: Vec<ResolvedHeader>,
    pub disabled_auto_headers: Vec<String>,
    pub body: ResolvedBody,
    pub settings: EffectiveSettings,
    /// Auth applied by the transport per hop; header/query auth is already in `headers`/`params`.
    pub auth: WireAuth,
}

/// A header row to send, with where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedHeader {
    pub name: String,
    pub value: String,
    pub origin: HeaderOrigin,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedBody {
    None,
    Raw { lang: RawLang, text: String },
    FormUrlencoded(Vec<(String, String)>),
    Multipart(Vec<ResolvedPart>),
    Binary(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPart {
    pub name: String,
    pub value: ResolvedPartValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPartValue {
    Text(String),
    File {
        /// The file read for the part.
        path: PathBuf,
        /// Sent as `filename=` and used to guess a missing Content-Type: the name the
        /// user picked, which `path` may no longer end with once links are resolved.
        file_name: String,
        content_type: Option<String>,
    },
}
