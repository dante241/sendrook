use serde::{Deserialize, Serialize};

use crate::{Body, KeyValue, Request, RequestSettings, url};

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
    ///
    /// `url` never holds a query: a `Url` edit moves it into `params` (disabled
    /// rows, absent from the URL text, are kept) and rebuilds `path_params`
    /// from the `:name` segments, keeping values by name.
    pub fn apply(&mut self, edit: RequestEdit) {
        match edit {
            RequestEdit::Name(v) => self.name = v,
            RequestEdit::Method(v) => self.method = v,
            RequestEdit::Url(v) => {
                let (base, mut params) = url::split_url(&v);
                params.extend(self.params.drain(..).filter(|p| !p.enabled));
                self.params = params;
                self.path_params = url::path_params(&base)
                    .into_iter()
                    .map(|name| {
                        self.path_params
                            .iter()
                            .find(|p| p.key == name)
                            .cloned()
                            .unwrap_or_else(|| KeyValue::new(name, ""))
                    })
                    .collect();
                self.url = base;
            }
            RequestEdit::Params(v) => self.params = v,
            RequestEdit::PathParams(v) => self.path_params = v,
            RequestEdit::Headers(v) => self.headers = v,
            RequestEdit::DisabledAutoHeaders(v) => self.disabled_auto_headers = v,
            RequestEdit::Body(v) => self.body = v,
            RequestEdit::Settings(v) => self.settings = v,
        }
    }
}
