//! Requests as Python `requests` code.

use std::fmt::Write as _;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use crate::export::lit::{comment_text, mask_proxy_password};

const LANG: &str = "python-requests";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut warnings = Vec::new();
    let mut imports = vec!["import requests".to_owned()];
    let mut notes = Vec::new();
    let mut args = vec![lit(&compose_url(&req.url, &params(req)))];

    let mut headers: Vec<(&str, String)> = Vec::new();
    for h in &req.headers {
        // A dict holds one value per name: repeated headers are joined like HTTP does.
        match headers
            .iter_mut()
            .find(|(name, _)| name.eq_ignore_ascii_case(&h.name))
        {
            Some((_, value)) => {
                value.push_str(", ");
                value.push_str(&h.value);
            }
            None => headers.push((&h.name, h.value.clone())),
        }
    }
    if !headers.is_empty() {
        let rows = headers
            .iter()
            // http.client encodes `str` header values as Latin-1; bytes go out as UTF-8.
            .map(|(k, v)| {
                let encode = if v.is_ascii() { "" } else { ".encode()" };
                format!("{}: {}{encode}", lit(k), lit(v))
            })
            .collect::<Vec<_>>()
            .join(", ");
        args.push(format!("headers={{{rows}}}"));
    }

    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => args.push(format!("data={}.encode()", lit(text))),
        ResolvedBody::FormUrlencoded(fields) => args.push(format!("data=[{}]", pairs(fields))),
        ResolvedBody::Multipart(parts) => {
            let parts = parts
                .iter()
                .map(|part| {
                    let value = match &part.value {
                        ResolvedPartValue::Text(value) => format!("(None, {})", lit(value)),
                        ResolvedPartValue::File {
                            path,
                            file_name,
                            content_type,
                        } => {
                            let open = format!("open({}, \"rb\")", lit(&path.to_string_lossy()));
                            match content_type {
                                Some(ct) => format!("({}, {open}, {})", lit(file_name), lit(ct)),
                                None => format!("({}, {open})", lit(file_name)),
                            }
                        }
                    };
                    format!("({}, {value})", lit(&part.name))
                })
                .collect::<Vec<_>>()
                .join(", ");
            args.push(format!("files=[{parts}]"));
        }
        ResolvedBody::Binary(path) => {
            args.push(format!(
                "data=open({}, \"rb\")",
                lit(&path.to_string_lossy())
            ));
        }
    }

    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { username, .. } => {
            imports.push("from requests.auth import HTTPDigestAuth".to_owned());
            args.push(format!("auth=HTTPDigestAuth({}, \"***\")", lit(username)));
        }
        WireAuth::AwsSigV4 { .. } => {
            notes.push(
                "AWS Signature V4 is not built into requests: sign the request by hand.".to_owned(),
            );
            warnings.push(
                Diagnostic::new(
                    "export.auth_unsupported",
                    format!("{LANG}: AWS Signature V4 auth is not supported"),
                )
                .arg("lang", LANG)
                .arg("auth", "aws_sigv4"),
            );
        }
    }

    let s = &req.settings;
    if s.timeout_ms > 0 {
        args.push(format!("timeout={}", s.timeout_ms as f64 / 1000.0));
    }
    if !s.verify_tls {
        args.push("verify=False".to_owned());
    }
    if let Some(proxy) = &s.proxy {
        let p = lit(&mask_proxy_password(proxy));
        args.push(format!("proxies={{\"http\": {p}, \"https\": {p}}}"));
    }
    if let Some(cert) = &s.client_cert {
        args.push(format!(
            "cert=({}, {})",
            lit(&cert.cert_path),
            lit(&cert.key_path)
        ));
    }
    if !s.follow_redirects {
        args.push("allow_redirects=False".to_owned());
    }

    let mut out = String::new();
    for note in &notes {
        let _ = writeln!(out, "# {}", comment_text(note));
    }
    for import in &imports {
        let _ = writeln!(out, "{import}");
    }
    out.push('\n');
    let mut client = "requests";
    if s.follow_redirects && s.max_redirects != 10 {
        // requests defaults to 30; only a session can change the limit.
        let _ = writeln!(
            out,
            "session = requests.Session()\nsession.max_redirects = {}\n",
            s.max_redirects
        );
        client = "session";
    }
    // `requests.head` would not follow redirects, so only these get the shorthand.
    let call = match req.method.as_str() {
        m @ ("GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS") => {
            format!("{client}.{}(", m.to_ascii_lowercase())
        }
        m => {
            args.insert(0, lit(m));
            format!("{client}.request(")
        }
    };
    let _ = writeln!(out, "response = {call}");
    for arg in &args {
        let _ = writeln!(out, "    {arg},");
    }
    out.push_str(")\nprint(response.status_code)\nprint(response.text)\n");
    Snippet {
        text: out,
        warnings,
    }
}

fn params(req: &ResolvedRequest) -> Vec<KeyValue> {
    req.params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect()
}

fn pairs(fields: &[(String, String)]) -> String {
    fields
        .iter()
        .map(|(k, v)| format!("({}, {})", lit(k), lit(v)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `s` as a double-quoted Python literal; every `\` is escaped, controls as `\xNN`.
fn lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                let _ = write!(out, "\\x{:02x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
