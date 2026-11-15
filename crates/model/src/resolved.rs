use crate::{EffectiveSettings, RawLang};
use std::path::PathBuf;

/// A request with inheritance, variables and disabled rows already applied; ready to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRequest {
    pub method: String,
    /// Without `params`.
    pub url: String,
    /// Enabled only.
    pub params: Vec<(String, String)>,
    /// Enabled only, user order.
    pub headers: Vec<(String, String)>,
    pub disabled_auto_headers: Vec<String>,
    pub body: ResolvedBody,
    pub settings: EffectiveSettings,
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
