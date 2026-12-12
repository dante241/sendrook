use serde::{Deserialize, Serialize};

use crate::{Assertion, Auth, Body, KeyValue, Request, RequestSettings, Scripts, url};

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
    Description(String),
    Auth(Auth),
    Scripts(Scripts),
    Assertions(Vec<Assertion>),
}

impl Request {
    /// Applies `edit`, keeping `url`, `params` and `path_params` in sync.
    ///
    /// `url` never holds a query: a `Url` edit moves it into `params` (disabled
    /// rows, absent from the URL text, are kept; enabled rows matched by key,
    /// else by position, keep their description and extra keys) and rebuilds
    /// `path_params` from the `:name` segments, keeping values by name.
    pub fn apply(&mut self, edit: RequestEdit) {
        match edit {
            RequestEdit::Name(v) => self.name = v,
            RequestEdit::Auth(v) => self.auth = v,
            RequestEdit::Method(v) => self.method = v,
            RequestEdit::Url(v) => {
                let (base, mut params) = url::split_url(&v);
                let (old, disabled): (Vec<_>, Vec<_>) =
                    self.params.drain(..).partition(|p| p.enabled);
                keep_param_metadata(&mut params, old);
                params.extend(disabled);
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
            RequestEdit::Description(v) => self.description = v,
            RequestEdit::Scripts(v) => self.scripts = v,
            RequestEdit::Assertions(v) => self.assertions = v,
        }
    }
}

/// Copies `description` and extra keys from `old` rows onto `params`: first to
/// rows with the same key, then remaining rows by position (a renamed key).
fn keep_param_metadata(params: &mut [KeyValue], old: Vec<KeyValue>) {
    let mut old: Vec<Option<KeyValue>> = old.into_iter().map(Some).collect();
    let mut matched = vec![false; params.len()];
    for (p, done) in params.iter_mut().zip(&mut matched) {
        if let Some(o) = old
            .iter_mut()
            .find(|o| o.as_ref().is_some_and(|o| o.key == p.key))
            .and_then(Option::take)
        {
            (p.description, p.extra, *done) = (o.description, o.extra, true);
        }
    }
    for ((p, done), o) in params.iter_mut().zip(matched).zip(old) {
        if let (false, Some(o)) = (done, o) {
            (p.description, p.extra) = (o.description, o.extra);
        }
    }
}
