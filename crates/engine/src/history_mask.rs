//! What history keeps of a send: masked like the console, plus credentials typed into
//! the request and the values of sensitive JSON fields in the bodies.

use std::fs;

use sendrook_grpc::error::GrpcError;
use sendrook_mcp::error::McpError;
use sendrook_model::{
    Auth, Body, HistoryBody, HistoryPart, Id, McpTransport, MessageFormat, PartValue, Request,
    ResolvedBody,
};
use serde::Serialize;

use crate::console::cut_at;
use crate::console_redact::{MASK, Secrets, is_secret_header, is_secret_param};
use crate::leaks::{self, AUTH_KEYS, auth_secret_mut};
use crate::path_str;
use crate::sensitive::QUERY;
use crate::{Engine, EngineError};

/// Masks the credentials typed into `request` (the URL userinfo password, sensitive
/// header, query, form, auth and stdio environment values, sensitive JSON fields of a
/// raw body, a saved text message or publish, an MQTT will payload, a gRPC message or
/// MCP call arguments, the userinfo password and query of a WSDL URL); `{{…}}`
/// templates hold no value and stay. True when anything was masked.
pub fn mask_template(request: &mut Request) -> bool {
    let mut hit = false;
    for row in &mut request.headers {
        if is_secret_header(&row.key) {
            hit |= mask_literal(&mut row.value);
        }
    }
    for row in &mut request.params {
        if is_secret_param(&row.key) {
            hit |= mask_literal(&mut row.value);
        }
    }
    hit |= mask_url_userinfo(&mut request.url);
    hit |= mask_url_query(&mut request.url);
    for key in AUTH_KEYS {
        if let Some(value) = auth_secret_mut(&mut request.auth, key) {
            hit |= mask_literal(value);
        }
    }
    match &mut request.body {
        Body::Raw { text, .. } => hit |= mask_json_text(text),
        Body::FormUrlencoded { fields, .. } => {
            for row in fields {
                if is_secret_param(&row.key) {
                    hit |= mask_literal(&mut row.value);
                }
            }
        }
        Body::Multipart { parts, .. } => {
            for part in parts {
                if let PartValue::Text { value, .. } = &mut part.value
                    && is_secret_param(&part.name)
                {
                    hit |= mask_literal(value);
                }
            }
        }
        Body::Graphql { variables, .. } => hit |= mask_json_text(variables),
        Body::None | Body::Binary { .. } => {}
    }
    let messages = request.realtime.iter_mut().flat_map(|r| &mut r.messages);
    for m in messages.filter(|m| m.format != MessageFormat::Binary) {
        hit |= mask_json_text(&mut m.text);
    }
    if let Some(grpc) = &mut request.grpc {
        hit |= mask_json_text(&mut grpc.message);
    }
    if let Some(mcp) = &mut request.mcp {
        if let Some(call) = &mut mcp.call {
            hit |= mask_json_text(&mut call.arguments);
        }
        if let McpTransport::Stdio { env, .. } = &mut mcp.transport {
            for row in env.iter_mut().filter(|row| is_secret_param(&row.key)) {
                hit |= mask_literal(&mut row.value);
            }
        }
    }
    if let Some(ws) = &mut request.graphql_ws {
        hit |= mask_json_text(&mut ws.init_payload);
    }
    if let Some(sio) = &mut request.socketio {
        hit |= mask_json_text(&mut sio.auth);
    }
    if let Some(mqtt) = &mut request.mqtt {
        if let Some(will) = &mut mqtt.will {
            hit |= mask_json_text(&mut will.payload);
        }
        let saved = mqtt.messages.iter_mut();
        for m in saved.filter(|m| m.format != MessageFormat::Binary) {
            hit |= mask_json_text(&mut m.payload);
        }
    }
    if let Some(soap) = &mut request.soap {
        hit |= mask_url_userinfo(&mut soap.wsdl);
        hit |= mask_url_query(&mut soap.wsdl);
    }
    hit
}

/// A request as it may leave the machine: its current draft with every credential and
/// secret shape masked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MaskedRequest {
    pub request: Request,
    /// The draft differs from the saved request.
    pub unsaved: bool,
}

impl Engine {
    /// The current draft of request `id` (unsaved edits included) masked: secrets and
    /// auth values kept as `{{var}}` or `***`, sensitive typed header and query values
    /// `***`, known secret shapes of the body `***`. A collection or folder is
    /// `export.not_a_request`; an unknown id fails as [`Engine::request`] does.
    pub async fn request_masked(&self, id: Id) -> Result<MaskedRequest, EngineError> {
        let draft = match self.request(id).await {
            Ok(draft) => draft,
            Err(e) => {
                return Err(match self.item_config(id).await {
                    Ok(_) => EngineError::ExportNotARequest,
                    Err(_) => e,
                });
            }
        };
        let mut request = draft.request;
        mask_template(&mut request);
        mask_plugin_fields(&mut request.auth);
        mask_body_leaks(&mut request.body);
        Ok(MaskedRequest {
            request,
            unsaved: draft.dirty,
        })
    }
}

/// Masks every typed value of a plugin auth: its fields hold whatever the plugin asks
/// for, secrets included; only the variable references (`{{…}}`) are kept.
fn mask_plugin_fields(auth: &mut Auth) {
    if let Auth::Plugin(plugin) = auth {
        for value in plugin.fields.values_mut() {
            if !value.trim().is_empty() && !value.contains("{{") {
                *value = MASK.to_owned();
            }
        }
    }
}

/// Masks the known secret shapes in the texts of `body`.
fn mask_body_leaks(body: &mut Body) {
    let mask = |text: &mut String| *text = leaks::mask_text(text).0;
    match body {
        Body::Raw { text, .. } => mask(text),
        Body::FormUrlencoded { fields, .. } => fields.iter_mut().for_each(|f| mask(&mut f.value)),
        Body::Multipart { parts, .. } => {
            for part in parts {
                if let PartValue::Text { value, .. } = &mut part.value {
                    mask(value);
                }
            }
        }
        Body::Graphql {
            query, variables, ..
        } => {
            mask(query);
            mask(variables);
        }
        Body::None | Body::Binary { .. } => {}
    }
}

/// `e` with every secret of `secrets` masked in the texts it carries: an error built
/// after a prepare may quote an interpolated value (a gRPC message parse error, a
/// program, a server's stderr). HTTP errors are hidden at their source
/// (`Prepared::hide`).
pub(crate) fn scrub_error(mut e: EngineError, secrets: &Secrets) -> EngineError {
    let texts: Vec<&mut String> = match &mut e {
        EngineError::Grpc(e) => match e {
            GrpcError::ReflectionUnavailable { status: text }
            | GrpcError::ProtoNotFound { file: text }
            | GrpcError::MethodNotFound { method: text }
            | GrpcError::MessageInvalid { message: text, .. }
            | GrpcError::MetadataInvalid { name: text }
            | GrpcError::CompressionUnsupported { encoding: text } => vec![text],
            GrpcError::ProtoInvalid { file, message, .. } => vec![file, message],
            GrpcError::Http(_)
            | GrpcError::MessageTooLarge { .. }
            | GrpcError::PathOutside { .. } => vec![],
        },
        EngineError::Mcp(e) => match e {
            McpError::SpawnFailed { program, reason } => vec![program, reason],
            McpError::ServerExited { stderr: text, .. }
            | McpError::RpcError { message: text, .. }
            | McpError::Timeout { method: text }
            | McpError::VersionUnsupported { version: text } => vec![text],
            _ => vec![],
        },
        EngineError::PathOutside { path } => {
            if let Some(clean) = secrets.scrub(&path.to_string_lossy()) {
                *path = clean.into();
            }
            vec![]
        }
        _ => vec![],
    };
    for text in texts {
        secrets.scrub_in_place(text);
    }
    e
}

/// Masks the sensitive JSON fields of `text`; true when anything was masked.
fn mask_json_text(text: &mut String) -> bool {
    match mask_json(text.as_bytes(), true) {
        Some(clean) => {
            *text = String::from_utf8_lossy(&clean).into_owned();
            true
        }
        None => false,
    }
}

/// Replaces a typed value with [`MASK`]; true when it did.
fn mask_literal(value: &mut String) -> bool {
    if value.trim().is_empty() || value == MASK || value.contains("{{") {
        return false;
    }
    *value = MASK.to_owned();
    true
}

/// Masks the password typed into the userinfo of `url` (`user:***@host`).
fn mask_url_userinfo(url: &mut String) -> bool {
    let Some(scheme) = url.find("://") else {
        return false;
    };
    let start = scheme + 3;
    let end = url[start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| start + i);
    let Some(at) = url[start..end].rfind('@').map(|i| start + i) else {
        return false;
    };
    let Some(colon) = url[start..at].find(':').map(|i| start + i) else {
        return false;
    };
    let mut password = url[colon + 1..at].to_owned();
    if !mask_literal(&mut password) {
        return false;
    }
    url.replace_range(colon + 1..at, &password);
    true
}

/// Masks the typed values of sensitive query parameters written in `url`.
fn mask_url_query(url: &mut String) -> bool {
    let end = url.find('#').unwrap_or(url.len());
    let Some(start) = url[..end].find('?') else {
        return false;
    };
    let mut hit = false;
    let pairs: Vec<String> = url[start + 1..end]
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) if is_secret_param(key) => {
                let mut value = value.to_owned();
                hit |= mask_literal(&mut value);
                format!("{key}={value}")
            }
            _ => pair.to_owned(),
        })
        .collect();
    if hit {
        url.replace_range(start + 1..end, &pairs.join("&"));
    }
    hit
}

/// `text` with the string value of every JSON field named in `sensitive::QUERY` (any
/// case) replaced by [`MASK`], keeping the rest byte for byte; a value cut by the end
/// of `text` is masked to the end. With `keep_templates` a value holding `{{` stays.
/// `None` when nothing was masked.
pub fn mask_json(text: &[u8], keep_templates: bool) -> Option<Vec<u8>> {
    let len = text.len();
    let mut out = Vec::new();
    let (mut copied, mut i) = (0, 0);
    while i < len {
        if text[i] != b'"' {
            i += 1;
            continue;
        }
        let key_end = string_end(text, i + 1);
        if key_end >= len {
            break;
        }
        let key = &text[i + 1..key_end];
        i = key_end + 1;
        let colon = skip_space(text, i);
        if text.get(colon) != Some(&b':') {
            continue;
        }
        let quote = skip_space(text, colon + 1);
        if text.get(quote) != Some(&b'"') || !is_secret_key(key) {
            continue;
        }
        let value_end = string_end(text, quote + 1);
        let value = &text[quote + 1..value_end];
        let keep = value.is_empty()
            || value == MASK.as_bytes()
            || (keep_templates && value.windows(2).any(|w| w == b"{{"));
        if !keep {
            out.extend_from_slice(&text[copied..quote + 1]);
            out.extend_from_slice(MASK.as_bytes());
            copied = value_end;
        }
        i = value_end + 1;
    }
    if copied == 0 {
        return None;
    }
    out.extend_from_slice(&text[copied..]);
    Some(out)
}

/// Index of the quote closing the JSON string whose content starts at `from`, or the
/// length of `text` when it is cut.
fn string_end(text: &[u8], from: usize) -> usize {
    let mut i = from;
    while i < text.len() {
        match text[i] {
            b'\\' => i += 2,
            b'"' => return i,
            _ => i += 1,
        }
    }
    text.len()
}

fn skip_space(text: &[u8], from: usize) -> usize {
    from + (text[from.min(text.len())..].iter())
        .take_while(|b| b.is_ascii_whitespace())
        .count()
}

fn is_secret_key(key: &[u8]) -> bool {
    std::str::from_utf8(key).is_ok_and(|k| QUERY.iter().any(|q| k.eq_ignore_ascii_case(q)))
}

/// `text` scrubbed of known secrets and sensitive JSON values; true when masked.
fn mask_text(text: &str, secrets: &Secrets) -> (String, bool) {
    let mut text = text.to_owned();
    let mut hit = secrets.scrub_in_place(&mut text);
    if let Some(clean) = mask_json(text.as_bytes(), false) {
        text = String::from_utf8_lossy(&clean).into_owned();
        hit = true;
    }
    (text, hit)
}

/// The first bytes of a response body, masked, at most `max` bytes.
pub(crate) fn response_body(prefix: &[u8], secrets: &Secrets, max: usize) -> (Vec<u8>, bool) {
    let scrubbed = secrets.scrub_bytes(prefix);
    let mut hit = scrubbed.is_some();
    let mut bytes = scrubbed.unwrap_or_else(|| prefix.to_vec());
    if let Some(clean) = mask_json(&bytes, false) {
        bytes = clean;
        hit = true;
    }
    bytes.truncate(max);
    (bytes, hit)
}

/// What history keeps of the request body sent: masked text cut to `max` bytes, form
/// pairs, multipart part names with their file paths, the binary file path and size
/// (file contents are never copied). Reads file sizes: call off async threads.
pub(crate) fn request_body(
    body: &ResolvedBody,
    secrets: &Secrets,
    max: usize,
) -> (HistoryBody, bool) {
    match body {
        ResolvedBody::None => (HistoryBody::None, false),
        ResolvedBody::Raw { text, .. } => {
            let (mut text, hit) = mask_text(text, secrets);
            let truncated = cut_at(&mut text, max);
            (HistoryBody::Text { text, truncated }, hit)
        }
        ResolvedBody::FormUrlencoded(pairs) => {
            let mut hit = false;
            let mut left = max;
            let fields = (pairs.iter())
                .map(|(name, value)| {
                    let mut value = value.clone();
                    if is_secret_param(name) && !value.is_empty() {
                        hit |= value != MASK;
                        value = MASK.to_owned();
                    } else {
                        hit |= secrets.scrub_in_place(&mut value);
                    }
                    cut_at(&mut value, left);
                    left -= value.len();
                    (name.clone(), value)
                })
                .collect();
            (HistoryBody::Form { fields }, hit)
        }
        ResolvedBody::Multipart(parts) => {
            let mut hit = false;
            let parts = (parts.iter())
                .map(|part| match &part.value {
                    sendrook_model::ResolvedPartValue::Text(value) => {
                        let (mut text, masked) = if is_secret_param(&part.name) {
                            (MASK.to_owned(), !value.is_empty())
                        } else {
                            mask_text(value, secrets)
                        };
                        hit |= masked;
                        cut_at(&mut text, max);
                        HistoryPart {
                            name: part.name.clone(),
                            file: None,
                            text: Some(text),
                        }
                    }
                    sendrook_model::ResolvedPartValue::File { path, .. } => HistoryPart {
                        name: part.name.clone(),
                        file: Some(path_str(path)),
                        text: None,
                    },
                })
                .collect();
            (HistoryBody::Multipart { parts }, hit)
        }
        ResolvedBody::Binary(path) => {
            let size = fs::metadata(path).map_or(0, |m| m.len());
            let path = path_str(path);
            (HistoryBody::File { path, size }, false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn masked(text: &str, keep: bool) -> String {
        String::from_utf8(mask_json(text.as_bytes(), keep).unwrap_or_else(|| text.into())).unwrap()
    }

    #[test]
    fn json_fields_named_sensitive_are_masked_in_place() {
        assert_eq!(
            masked(r#"{"access_token": "abc", "token_type":"Bearer"}"#, false),
            r#"{"access_token": "***", "token_type":"Bearer"}"#
        );
        assert_eq!(
            masked(r#"{"Password":"a\"b","n":1}"#, false),
            r#"{"Password":"***","n":1}"#
        );
        assert_eq!(masked(r#"["token", "x"]"#, false), r#"["token", "x"]"#);
    }

    #[test]
    fn a_cut_value_is_masked_to_the_end() {
        assert_eq!(
            masked(r#"{"refresh_token":"abcd"#, false),
            r#"{"refresh_token":"***"#
        );
    }

    #[test]
    fn templates_stay_when_asked() {
        let text = r#"{"password":"{{password}}"}"#;
        assert_eq!(masked(text, true), text);
        assert_eq!(masked(text, false), r#"{"password":"***"}"#);
    }

    #[test]
    fn typed_query_values_are_masked_but_templates_kept() {
        let mut url = "http://h/x?token=abc&q=1&api_key={{k}}#f".to_owned();
        assert!(mask_url_query(&mut url));
        assert_eq!(url, "http://h/x?token=***&q=1&api_key={{k}}#f");
    }

    #[test]
    fn typed_credentials_of_grpc_and_mcp_requests_are_masked() {
        use sendrook_model::{GrpcSpec, KeyValue, McpCall, McpCallKind, McpSpec, RequestKind};

        let mut grpc = Request::new_of_kind("g", RequestKind::Grpc);
        grpc.grpc = Some(GrpcSpec {
            message: r#"{"user":"a","password":"hunter2"}"#.into(),
            ..GrpcSpec::default()
        });
        assert!(mask_template(&mut grpc));
        let message = &grpc.grpc.as_ref().unwrap().message;
        assert_eq!(message, r#"{"user":"a","password":"***"}"#);

        let mut mcp = Request::new_of_kind("m", RequestKind::Mcp);
        mcp.mcp = Some(McpSpec {
            transport: McpTransport::Stdio {
                command: "node srv.js".into(),
                env: vec![
                    KeyValue::new("api_key", "sk-typed-1"),
                    KeyValue::new("API_TOKEN", "{{token}}"),
                    KeyValue::new("REGION", "eu"),
                ],
                cwd: None,
                extra: Default::default(),
            },
            call: Some(McpCall {
                kind: McpCallKind::Tool,
                name: "t".into(),
                arguments: r#"{"token":"s-77","q":1}"#.into(),
            }),
            extra: Default::default(),
        });
        assert!(mask_template(&mut mcp));
        let spec = mcp.mcp.unwrap();
        assert_eq!(spec.call.unwrap().arguments, r#"{"token":"***","q":1}"#);
        let McpTransport::Stdio { env, .. } = spec.transport else {
            panic!("stdio");
        };
        let values: Vec<&str> = env.iter().map(|kv| kv.value.as_str()).collect();
        assert_eq!(values, ["***", "{{token}}", "eu"]);
    }

    #[test]
    fn errors_built_from_interpolated_values_are_scrubbed() {
        let secrets = Secrets::of(&["k-9f2c".to_owned()]);
        let e = EngineError::from(GrpcError::MessageInvalid {
            line: 1,
            column: 9,
            message: r#"invalid type: string "k-9f2c", expected i32"#.into(),
        });
        let e = scrub_error(e, &secrets);
        assert!(!e.to_string().contains("k-9f2c"), "{e}");
        assert_eq!(
            e.args()["message"],
            r#"invalid type: string "***", expected i32"#
        );

        let e = EngineError::from(McpError::ServerExited {
            code: Some(1),
            stderr: "token k-9f2c refused".into(),
        });
        let e = scrub_error(e, &secrets);
        assert_eq!(e.args()["stderr"], "token *** refused");
    }
}
