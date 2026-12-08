//! Requests as wget command lines (`--method`/`--header`/`--body-data|--body-file`).

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use crate::export::lit::quote;

const LANG: &str = "wget";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut comments = Vec::new();
    let mut warnings = Vec::new();
    let mut args = vec!["--quiet".to_owned(), "--output-document=-".to_owned()];
    // `--body-data`/`--body-file` only work together with `--method`.
    if req.method != "GET" || req.body != ResolvedBody::None {
        args.push(format!("--method={}", quote(&req.method)));
    }
    for h in &req.headers {
        args.push(format!(
            "--header={}",
            quote(&format!("{}: {}", h.name, h.value))
        ));
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => args.push(format!("--body-data={}", quote(text))),
        ResolvedBody::FormUrlencoded(fields) => {
            let data: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
                .collect();
            args.push(format!("--body-data={}", quote(&data.join("&"))));
        }
        ResolvedBody::Multipart(parts) => {
            comments
                .push("# wget cannot send a multipart/form-data body; it is left out".to_owned());
            // The files it would have sent, so the user can attach them another way.
            for part in parts {
                if let ResolvedPartValue::File { path, .. } = &part.value {
                    comments.push(format!("#   {}: {}", part.name, path.display()));
                }
            }
            warnings.push(
                Diagnostic::new(
                    "export.setting_unsupported",
                    "wget cannot send multipart/form-data bodies",
                )
                .arg("lang", LANG)
                .arg("setting", "multipart"),
            );
        }
        ResolvedBody::Binary(path) => {
            args.push(format!(
                "--body-file={}",
                quote(&path.display().to_string())
            ));
        }
    }
    let s = &req.settings;
    let redirects = if s.follow_redirects {
        s.max_redirects
    } else {
        0
    };
    args.push(format!("--max-redirect={redirects}"));
    if !s.verify_tls {
        args.push("--no-check-certificate".into());
    }
    if s.timeout_ms > 0 {
        args.push(format!("--timeout={}", s.timeout_ms as f64 / 1000.0));
    }
    if let Some(proxy) = &s.proxy {
        args.push("-e use_proxy=yes".into());
        args.push(format!("-e {}", quote(&format!("http_proxy={proxy}"))));
        args.push(format!("-e {}", quote(&format!("https_proxy={proxy}"))));
    }
    if let Some(cert) = &s.client_cert {
        args.push(format!("--certificate={}", quote(&cert.cert_path)));
        args.push(format!("--private-key={}", quote(&cert.key_path)));
    }
    match &req.auth {
        WireAuth::None => {}
        // wget answers Basic and Digest challenges from --user/--password.
        WireAuth::Digest { username, .. } => {
            args.push(format!("--user={}", quote(username)));
            args.push("--password='***'".into());
        }
        WireAuth::AwsSigV4 { .. } => {
            comments.push("# AWS Signature V4 auth is not supported by wget".to_owned());
            warnings.push(
                Diagnostic::new(
                    "export.auth_unsupported",
                    "wget cannot sign requests with AWS Signature V4",
                )
                .arg("lang", LANG)
                .arg("auth", "aws_sigv4"),
            );
        }
    }
    let params: Vec<KeyValue> = req
        .params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();
    args.push(quote(&compose_url(&req.url, &params)));

    let mut text = String::new();
    for c in comments {
        text.push_str(&c);
        text.push('\n');
    }
    text.push_str("wget");
    for arg in args {
        text.push_str(" \\\n  ");
        text.push_str(&arg);
    }
    text.push('\n');
    Snippet { text, warnings }
}

/// `application/x-www-form-urlencoded` encoding: unreserved characters kept, the rest `%XX`.
fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}
