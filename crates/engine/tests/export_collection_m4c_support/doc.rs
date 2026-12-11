//! Lookups in exported HAR / OpenAPI documents.

use sendrook_model::ExportFormat;
use serde_json::Value;

use super::Cv;

impl Cv {
    /// `export_items(<name>, Har)` parsed.
    pub async fn har(&self, name: &str) -> Value {
        json(&self.export(name, ExportFormat::Har).await.text)
    }

    /// `export_items(<name>, Openapi3)` parsed.
    pub async fn openapi(&self, name: &str) -> Value {
        yaml_text(&self.export(name, ExportFormat::Openapi3).await.text)
    }
}

/// The value of request header `name` on the HAR entry whose `request.url` is `url`.
pub fn request_header<'a>(har: &'a Value, url: &str, name: &str) -> Option<&'a str> {
    header(entry(har, url), "request", name)
}

pub fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

pub fn yaml_text(text: &str) -> Value {
    sendrook_model::from_yaml(text).unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

/// The HAR entry whose `request.url` is `url`.
pub fn entry<'a>(har: &'a Value, url: &str) -> &'a Value {
    har["log"]["entries"]
        .as_array()
        .and_then(|es| es.iter().find(|e| e["request"]["url"] == url))
        .unwrap_or_else(|| panic!("no entry {url} in {har}"))
}

/// The value of header `name` (any case) on `side` (`request`/`response`) of `entry`.
pub fn header<'a>(entry: &'a Value, side: &str, name: &str) -> Option<&'a str> {
    entry[side]["headers"]
        .as_array()?
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|h| h["value"].as_str())
}

/// The OpenAPI parameter `name` declared `in` the given place on `paths./users.get`.
pub fn users_get_parameter<'a>(doc: &'a Value, name: &str, place: &str) -> &'a Value {
    doc["paths"]["/users"]["get"]["parameters"]
        .as_array()
        .and_then(|ps| ps.iter().find(|p| p["name"] == name && p["in"] == place))
        .unwrap_or_else(|| panic!("no {place} parameter {name} on GET /users in {doc}"))
}
