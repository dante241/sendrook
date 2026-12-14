//! HAR 1.2 captures: one collection named `name`, a folder per `host[:port]` in the
//! order first seen, a request `<METHOD> <path>` per entry and an example per
//! response. HTTP/2 pseudo-headers (`:authority`…) are left out with one warning per
//! file; the `cookies` arrays are ignored because the `Cookie` header carries them.

use sendrook_model::url::split_url;
use sendrook_model::{
    Auth, Body, Collection, Diagnostic, Example, ExampleBody, ExampleResponse, Extra, Folder,
    HttpVersion, Id, Item, KeyValue, MultipartPart, PartValue, RawLang, Request, RequestSettings,
};
use serde_json::{Map, Value};

use crate::{ImportError, Imported, ImportedExample, value};

type Object = Map<String, Value>;

/// `bytes` as a HAR capture, its collection named `name`.
pub fn parse(bytes: &[u8], name: &str) -> Result<Imported, ImportError> {
    let doc = value::decode(bytes)?;
    let log = doc
        .get("log")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("log", "missing log object"))?;
    let entries = log
        .get("entries")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("log.entries", "missing entries array"))?;

    let mut out = Importer {
        name,
        folders: vec![],
        examples: vec![],
        warnings: vec![],
        pseudo: 0,
    };
    for (i, entry) in entries.iter().enumerate() {
        let entry = entry
            .as_object()
            .ok_or_else(|| invalid(format!("log.entries[{i}]"), "not an object"))?;
        out.entry(entry, i)?;
    }

    if out.pseudo > 0 {
        out.warnings.push(
            Diagnostic::new(
                "import.har_pseudo_headers",
                format!("{name}: {} HTTP/2 pseudo-headers left out", out.pseudo),
            )
            .arg("location", name)
            .arg("count", out.pseudo.to_string()),
        );
    }
    let collection = Collection {
        id: Id::new(),
        name: name.to_owned(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: out.folders.into_iter().map(Item::Folder).collect(),
        extra: Extra::new(),
        scripts: Default::default(),
    };
    Ok(Imported {
        collections: vec![collection],
        examples: out.examples,
        warnings: out.warnings,
        ..Imported::default()
    })
}

struct Importer<'a> {
    name: &'a str,
    folders: Vec<Folder>,
    examples: Vec<ImportedExample>,
    warnings: Vec<Diagnostic>,
    pseudo: usize,
}

impl Importer<'_> {
    fn entry(&mut self, entry: &Object, index: usize) -> Result<(), ImportError> {
        let request = entry
            .get("request")
            .and_then(Value::as_object)
            .ok_or_else(|| invalid(format!("log.entries[{index}].request"), "missing request"))?;
        let method = str_of(request.get("method")).to_ascii_uppercase();
        let (url, params) = split_url(str_of(request.get("url")));
        let (host, path) = host_and_path(&url);
        let request_name = format!("{method} {path}");
        let location = format!("{} / {host} / {request_name}", self.name);

        let headers = self.headers(request.get("headers"));
        let body = self.body(request.get("postData"), &location);
        let request = Request {
            kind: Default::default(),
            realtime: None,
            grpc: None,
            mcp: None,
            graphql_ws: None,
            socketio: None,
            mqtt: None,
            soap: None,
            id: Id::new(),
            name: request_name,
            method,
            url,
            params,
            path_params: vec![],
            headers: headers
                .into_iter()
                .map(|(k, v)| KeyValue::new(k, v))
                .collect(),
            disabled_auto_headers: vec![],
            body,
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
            assertions: vec![],
        };
        if let Some(response) = entry.get("response").and_then(Value::as_object) {
            let example = self.example(response, request.id);
            self.examples.push(example);
        }
        self.folder(host).items.push(Item::Request(request));
        Ok(())
    }

    /// The folder named `host`, created at the end when new.
    fn folder(&mut self, host: String) -> &mut Folder {
        let at = match self.folders.iter().position(|f| f.name == host) {
            Some(at) => at,
            None => {
                self.folders.push(Folder {
                    id: Id::new(),
                    name: host,
                    auth: Auth::Inherit,
                    settings: RequestSettings::default(),
                    description: String::new(),
                    variables: vec![],
                    headers: vec![],
                    items: vec![],
                    extra: Extra::new(),
                    scripts: Default::default(),
                });
                self.folders.len() - 1
            }
        };
        &mut self.folders[at]
    }

    /// `[{name, value}]` rows without pseudo-headers, which are counted.
    fn headers(&mut self, rows: Option<&Value>) -> Vec<(String, String)> {
        let mut out = vec![];
        for row in rows.and_then(Value::as_array).into_iter().flatten() {
            let name = str_of(row.get("name"));
            if name.starts_with(':') {
                self.pseudo += 1;
            } else {
                out.push((name.to_owned(), str_of(row.get("value")).to_owned()));
            }
        }
        out
    }

    /// `postData` by `mimeType`: form fields, multipart parts, else raw text.
    fn body(&mut self, post: Option<&Value>, location: &str) -> Body {
        let Some(post) = post.and_then(Value::as_object) else {
            return Body::None;
        };
        let mime = str_of(post.get("mimeType"));
        let essence = mime
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let params = post.get("params").and_then(Value::as_array);
        let params = params.filter(|p| !p.is_empty());
        let text = str_of(post.get("text"));
        match (essence.as_str(), params) {
            ("application/x-www-form-urlencoded", Some(params)) => Body::form_urlencoded(
                params
                    .iter()
                    .map(|p| KeyValue::new(str_of(p.get("name")), str_of(p.get("value"))))
                    .collect(),
            ),
            ("application/x-www-form-urlencoded", None) => {
                Body::form_urlencoded(split_url(&format!("?{text}")).1)
            }
            ("multipart/form-data", Some(params)) => Body::Multipart {
                parts: params.iter().map(|p| self.part(p, location)).collect(),
                extra: Extra::new(),
            },
            _ if text.is_empty() => Body::None,
            _ => Body::raw(raw_lang(&essence), text),
        }
    }

    /// A multipart `param`; one with `fileName` becomes a file part without a path.
    fn part(&mut self, param: &Value, location: &str) -> MultipartPart {
        let name = str_of(param.get("name"));
        let value = if param.get("fileName").is_some() {
            self.warnings.push(
                Diagnostic::new(
                    "import.har_file_part",
                    format!("{location}: file part {name} was not captured; choose a file"),
                )
                .arg("location", location),
            );
            PartValue::File {
                path: String::new(),
                content_type: Some(str_of(param.get("contentType")))
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned),
                extra: Extra::new(),
            }
        } else {
            PartValue::Text {
                value: str_of(param.get("value")).to_owned(),
                extra: Extra::new(),
            }
        };
        MultipartPart::new(name, value)
    }

    fn example(&mut self, response: &Object, request_id: Id) -> ImportedExample {
        let status = response
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|s| u16::try_from(s).ok())
            .unwrap_or(0);
        let reason = str_of(response.get("statusText")).trim().to_owned();
        let name = if reason.is_empty() {
            status.to_string()
        } else {
            format!("{status} {reason}")
        };
        let headers = self.headers(response.get("headers"));
        let content = response.get("content");
        let text = str_of(content.and_then(|c| c.get("text")));
        let body = if str_of(content.and_then(|c| c.get("encoding"))) == "base64" {
            decode_base64(text)
        } else {
            text.as_bytes().to_vec()
        };
        ImportedExample {
            example: Example {
                id: Id::new(),
                request_id,
                name,
                response: ExampleResponse {
                    status,
                    reason,
                    version: http_version(str_of(response.get("httpVersion"))),
                    headers,
                    body: ExampleBody::File {
                        path: String::new(),
                    },
                    extra: Extra::new(),
                },
                extra: Extra::new(),
            },
            body,
        }
    }
}

/// `host[:port]` (port only when not the scheme's default) and the path (`/` when
/// empty) of `url`, which has no query.
fn host_and_path(url: &str) -> (String, String) {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, path) = rest.find('/').map_or((rest, ""), |at| rest.split_at(at));
    let authority = authority.rsplit('@').next().unwrap_or_default();
    let default_port = match scheme.to_ascii_lowercase().as_str() {
        "http" | "ws" => Some(":80"),
        "https" | "wss" => Some(":443"),
        _ => None,
    };
    let host = default_port
        .and_then(|port| authority.strip_suffix(port))
        .unwrap_or(authority);
    let path = if path.is_empty() { "/" } else { path };
    (host.to_ascii_lowercase(), path.to_owned())
}

fn http_version(text: &str) -> HttpVersion {
    let text = text.to_ascii_lowercase();
    if text.starts_with("http/2")
        || text.starts_with("h2")
        || text.starts_with("h3")
        || text.starts_with("http/3")
    {
        HttpVersion::Http2
    } else {
        HttpVersion::Http11
    }
}

fn raw_lang(essence: &str) -> RawLang {
    if essence.contains("json") {
        RawLang::Json
    } else if essence.contains("xml") {
        RawLang::Xml
    } else if essence.contains("html") {
        RawLang::Html
    } else if essence.contains("javascript") {
        RawLang::Javascript
    } else {
        RawLang::Text
    }
}

/// Standard base64 (padding optional, whitespace ignored); stops at the first byte
/// outside the alphabet.
fn decode_base64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b if b.is_ascii_whitespace() => continue,
            _ => break,
        };
        acc = ((acc << 6) | u32::from(v)) & 0xFFFF;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

fn str_of(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

fn invalid(location: impl Into<String>, reason: &str) -> ImportError {
    ImportError::Invalid {
        location: location.into(),
        reason: reason.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_decodes_with_and_without_padding() {
        assert_eq!(decode_base64("aGVsbG8="), b"hello");
        assert_eq!(decode_base64("aGVsbG8"), b"hello");
        assert_eq!(decode_base64("aGVs\nbG8h"), b"hello!");
    }

    #[test]
    fn default_ports_are_dropped_from_the_host() {
        assert_eq!(host_and_path("https://a.test:443").0, "a.test");
        assert_eq!(host_and_path("http://a.test:8080/x").0, "a.test:8080");
        assert_eq!(host_and_path("http://a.test/x/y").1, "/x/y");
    }
}
