//! Requests as Rust reqwest (blocking) code.

use std::fmt::Write as _;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use crate::export::lit::{comment_text, mask_proxy_password};

const LANG: &str = "rust-reqwest";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let mut features = vec!["blocking"];
    let multipart = matches!(req.body, ResolvedBody::Multipart(_));
    if multipart {
        features.push("multipart");
    }
    let s = &req.settings;
    if s.client_cert.is_some() {
        features.push("rustls-tls");
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { .. } => unsupported_auth(&mut warnings, &mut notes, "digest", "Digest"),
        WireAuth::AwsSigV4 { .. } => {
            unsupported_auth(&mut warnings, &mut notes, "aws_sigv4", "AWS Signature V4");
        }
    }

    let features = features
        .iter()
        .map(|f| format!("\"{f}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let mut out =
        format!("// Cargo.toml: reqwest = {{ version = \"0.12\", features = [{features}] }}\n");
    for note in &notes {
        let _ = writeln!(out, "// {}", comment_text(note));
    }
    if multipart {
        out.push_str("use reqwest::blocking::multipart::{Form, Part};\n");
    }
    out.push_str("\nfn main() -> Result<(), Box<dyn std::error::Error>> {\n");

    let mut builder = Vec::new();
    if s.timeout_ms > 0 {
        builder.push(format!(
            ".timeout(std::time::Duration::from_millis({}))",
            s.timeout_ms
        ));
    }
    if !s.follow_redirects {
        builder.push(".redirect(reqwest::redirect::Policy::none())".to_owned());
    } else if s.max_redirects != 10 {
        builder.push(format!(
            ".redirect(reqwest::redirect::Policy::limited({}))",
            s.max_redirects
        ));
    }
    if !s.verify_tls {
        builder.push(".danger_accept_invalid_certs(true)".to_owned());
    }
    if let Some(proxy) = &s.proxy {
        builder.push(format!(
            ".proxy(reqwest::Proxy::all({})?)",
            lit(&mask_proxy_password(proxy))
        ));
    }
    if let Some(cert) = &s.client_cert {
        let _ = writeln!(
            out,
            "    let mut pem = std::fs::read({})?;\n    pem.extend(std::fs::read({})?);",
            lit(&cert.cert_path),
            lit(&cert.key_path)
        );
        builder.push(".identity(reqwest::Identity::from_pem(&pem)?)".to_owned());
    }
    if builder.is_empty() {
        out.push_str("    let client = reqwest::blocking::Client::new();\n");
    } else {
        out.push_str("    let client = reqwest::blocking::Client::builder()\n");
        for call in &builder {
            let _ = writeln!(out, "        {call}");
        }
        out.push_str("        .build()?;\n");
    }

    if let ResolvedBody::Multipart(parts) = &req.body {
        out.push_str("    let form = Form::new()");
        for part in parts {
            match &part.value {
                ResolvedPartValue::Text(value) => {
                    let _ = write!(out, "\n        .text({}, {})", lit(&part.name), lit(value));
                }
                ResolvedPartValue::File {
                    path,
                    file_name,
                    content_type,
                } => {
                    let path = path.to_string_lossy();
                    let _ = write!(
                        out,
                        "\n        .part(\n            {},\n            Part::file({})?",
                        lit(&part.name),
                        lit(&path)
                    );
                    if !path.ends_with(file_name.as_str()) {
                        let _ = write!(out, "\n                .file_name({})", lit(file_name));
                    }
                    if let Some(ct) = content_type {
                        let _ = write!(out, "\n                .mime_str({})?", lit(ct));
                    }
                    out.push_str(",\n        )");
                }
            }
        }
        out.push_str(";\n");
    }

    let url = lit(&compose_url(&req.url, &params(req)));
    let _ = write!(out, "    let response = client");
    match req.method.as_str() {
        m @ ("GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD") => {
            let _ = write!(out, "\n        .{}({url})", m.to_ascii_lowercase());
        }
        m => {
            let _ = write!(
                out,
                "\n        .request(reqwest::Method::from_bytes({})?, {url})",
                byte_lit(m)
            );
        }
    }
    for h in &req.headers {
        // `&str` header values must be visible ASCII; others go in as UTF-8 bytes.
        let value = if h.value.is_ascii() {
            lit(&h.value)
        } else {
            format!(
                "reqwest::header::HeaderValue::from_bytes({}.as_bytes())?",
                lit(&h.value)
            )
        };
        let _ = write!(out, "\n        .header({}, {value})", lit(&h.name));
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => {
            let _ = write!(out, "\n        .body({})", lit(text));
        }
        ResolvedBody::FormUrlencoded(fields) => {
            let pairs = fields
                .iter()
                .map(|(k, v)| format!("({}, {})", lit(k), lit(v)))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = write!(out, "\n        .form(&[{pairs}])");
        }
        ResolvedBody::Multipart(_) => out.push_str("\n        .multipart(form)"),
        ResolvedBody::Binary(path) => {
            let _ = write!(
                out,
                "\n        .body(std::fs::read({})?)",
                lit(&path.to_string_lossy())
            );
        }
    }
    out.push_str("\n        .send()?;\n");
    out.push_str("    println!(\"{}\", response.status());\n");
    out.push_str("    println!(\"{}\", response.text()?);\n");
    out.push_str("    Ok(())\n}\n");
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

fn unsupported_auth(
    warnings: &mut Vec<Diagnostic>,
    notes: &mut Vec<String>,
    auth: &str,
    label: &str,
) {
    notes.push(format!(
        "{label} auth is not supported by reqwest: add the Authorization header by hand."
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

/// `s` as a Rust string literal: raw `r#"…"#` when it holds `"` or `\` and no control
/// characters besides newline/tab, else `"…"` with escapes.
fn lit(s: &str) -> String {
    let controls = s.chars().any(|c| c.is_control() && c != '\n' && c != '\t');
    if !controls && s.contains(['"', '\\']) {
        // Hash count = longest run of `#` after a `"`, plus one.
        let longest = s
            .match_indices('"')
            .map(|(i, _)| s[i + 1..].chars().take_while(|&c| c == '#').count())
            .max()
            .unwrap_or(0);
        let hashes = "#".repeat(longest + 1);
        return format!("r{hashes}\"{s}\"{hashes}");
    }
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
                let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A method name as a byte-string literal (`b"PURGE"`).
fn byte_lit(s: &str) -> String {
    let mut out = String::from("b\"");
    for b in s.bytes() {
        match b {
            b'"' | b'\\' => {
                out.push('\\');
                out.push(char::from(b));
            }
            0x20..=0x7e => out.push(char::from(b)),
            _ => {
                let _ = write!(out, "\\x{b:02x}");
            }
        }
    }
    out.push('"');
    out
}
