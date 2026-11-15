use serde::{Deserialize, Serialize};

use crate::{Body, KeyValue, Request, RequestSettings};

/// One user edit of a request, applied by [`Request::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RequestEdit {
    Name(String),
    Method(String),
    Url(String),
    Params(Vec<KeyValue>),
    PathParams(Vec<KeyValue>),
    Headers(Vec<KeyValue>),
    DisabledAutoHeaders(Vec<String>),
    Body(Body),
    Settings(RequestSettings),
}

impl Request {
    /// Applies `edit`, keeping `url`, `params` and `path_params` in sync.
    pub fn apply(&mut self, _edit: RequestEdit) {}
}
