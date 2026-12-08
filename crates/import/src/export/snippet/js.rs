//! Requests as JavaScript `fetch` code (Node.js 20+, ES module).

use std::fmt::Write as _;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use crate::export::lit::{comment_text, mask_proxy_password};

const LANG: &str = "js-fetch";

/// Headers `fetch` forbids or sets itself.
const FORBIDDEN: [&str; 3] = ["Host", "Content-Length", "Cookie"];

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let s = &req.settings;
    let mut setting = |name: &str, note: &str| {
        notes.push(format!("{note} cannot be set with fetch."));
        warnings.push(
            Diagnostic::new(
                "export.setting_unsupported",
                format!("{LANG}: setting {name} is not supported"),
            )
            .arg("lang", LANG)
            .arg("setting", name),
        );
    };
    if s.follow_redirects && s.max_redirects != 10 {
        setting("max_redirects", "A redirect limit");
    }
    if !s.verify_tls {
        setting("verify_tls", "Skipping TLS verification");
    }
    if let Some(proxy) = &s.proxy {
        setting(
            "proxy",
            &format!("The proxy {}", mask_proxy_password(proxy)),
        );
    }
    if s.client_cert.is_some() {
        setting("client_cert", "A client certificate");
    }
    let auth = match &req.auth {
        WireAuth::None => None,
        WireAuth::Digest { .. } => Some(("digest", "Digest")),
        WireAuth::AwsSigV4 { .. } => Some(("aws_sigv4", "AWS Signature V4")),
    };
    if let Some((auth, label)) = auth {
        notes.push(format!(
            "{label} auth is not supported by fetch: add the Authorization header by hand."
        ));
        warnings.push(
            Diagnostic::new(
                "export.auth_unsupported",
                format!("{LANG}: {label} auth is not supported"),
            )
            .arg("lang", LANG)
            .arg("auth", auth),
        );
    }
    let mut headers = Vec::new();
    for h in &req.headers {
        if let Some(name) = FORBIDDEN.iter().find(|f| f.eq_ignore_ascii_case(&h.name)) {
            notes.push(format!("Header {name} cannot be set with fetch."));
            warnings.push(
                Diagnostic::new(
                    "export.header_unsupported",
                    format!("{LANG}: header {name} is not supported"),
                )
                .arg("lang", LANG)
                .arg("name", h.name.as_str()),
            );
        } else {
            headers.push(h);
        }
    }

    let mut out = String::from("// Node.js 20+, run as an ES module (.mjs).\n");
    for note in &notes {
        let _ = writeln!(out, "// {}", comment_text(note));
    }
    let files = match &req.body {
        ResolvedBody::Binary(_) => true,
        ResolvedBody::Multipart(parts) => parts
            .iter()
            .any(|p| matches!(p.value, ResolvedPartValue::File { .. })),
        _ => false,
    };
    if files {
        out.push_str("import fs from \"node:fs\";\n");
    }
    out.push('\n');

    if let ResolvedBody::Multipart(parts) = &req.body {
        out.push_str("const form = new FormData();\n");
        for part in parts {
            match &part.value {
                ResolvedPartValue::Text(value) => {
                    let _ = writeln!(out, "form.append({}, {});", lit(&part.name), lit(value));
                }
                ResolvedPartValue::File {
                    path,
                    file_name,
                    content_type,
                } => {
                    let options = content_type
                        .as_ref()
                        .map(|ct| format!(", {{ type: {} }}", lit(ct)))
                        .unwrap_or_default();
                    let _ = writeln!(
                        out,
                        "form.append(\n  {},\n  await fs.openAsBlob({}{options}),\n  {},\n);",
                        lit(&part.name),
                        lit(&path.to_string_lossy()),
                        lit(file_name)
                    );
                }
            }
        }
        out.push('\n');
    }

    let url = compose_url(&req.url, &params(req));
    let _ = writeln!(out, "const response = await fetch({}, {{", lit(&url));
    if req.method != "GET" {
        let _ = writeln!(out, "  method: {},", lit(&req.method));
    }
    if !headers.is_empty() {
        out.push_str("  headers: [\n");
        for h in headers {
            // Header values are byte strings: UTF-8 text goes in as its bytes.
            let value = if h.value.is_ascii() {
                lit(&h.value)
            } else {
                format!("Buffer.from({}).toString(\"latin1\")", lit(&h.value))
            };
            let _ = writeln!(out, "    [{}, {value}],", lit(&h.name));
        }
        out.push_str("  ],\n");
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => {
            let _ = writeln!(out, "  body: {},", lit(text));
        }
        ResolvedBody::FormUrlencoded(fields) => {
            let pairs = fields
                .iter()
                .map(|(k, v)| format!("[{}, {}]", lit(k), lit(v)))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "  body: new URLSearchParams([{pairs}]),");
        }
        ResolvedBody::Multipart(_) => out.push_str("  body: form,\n"),
        ResolvedBody::Binary(path) => {
            let _ = writeln!(
                out,
                "  body: fs.readFileSync({}),",
                lit(&path.to_string_lossy())
            );
        }
    }
    if !s.follow_redirects {
        out.push_str("  redirect: \"manual\",\n");
    }
    if s.timeout_ms > 0 {
        let _ = writeln!(out, "  signal: AbortSignal.timeout({}),", s.timeout_ms);
    }
    out.push_str("});\nconsole.log(response.status);\nconsole.log(await response.text());\n");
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

/// `s` as a `JSON.stringify`-style double-quoted literal (also escapes U+2028/U+2029).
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
            '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
