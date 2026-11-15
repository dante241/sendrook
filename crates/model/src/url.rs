//! URL ⇄ query params ⇄ path params.

use crate::KeyValue;

/// Splits `input` into the URL without query and its decoded query params.
pub fn split_url(_input: &str) -> (String, Vec<KeyValue>) {
    Default::default()
}

/// `base` plus the enabled `params` as a query string.
pub fn compose_url(_base: &str, _params: &[KeyValue]) -> String {
    String::new()
}

/// Names of the `:name` path segments of `url`, in order.
pub fn path_params(_url: &str) -> Vec<String> {
    Vec::new()
}
