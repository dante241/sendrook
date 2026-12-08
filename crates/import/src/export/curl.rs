//! Requests as curl command lines.

use sendrook_model::url::compose_url;
use sendrook_model::{KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet};

use super::lit::quote;

/// A POSIX shell curl command sending `req`.
pub fn render(req: &ResolvedRequest) -> Snippet {
    let params: Vec<KeyValue> = req
        .params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();
    let mut out = format!("curl {}", quote(&compose_url(&req.url, &params)));
    let mut arg = |flag: &str, value: &str| {
        out.push_str(" \\\n  ");
        out.push_str(flag);
        if !value.is_empty() {
            out.push(' ');
            out.push_str(&quote(value));
        }
    };
    if req.method != "GET" || req.body != ResolvedBody::None {
        arg("-X", &req.method);
    }
    for h in &req.headers {
        arg("-H", &format!("{}: {}", h.name, h.value));
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => arg("--data-raw", text),
        ResolvedBody::FormUrlencoded(fields) => {
            for (k, v) in fields {
                arg("--data-urlencode", &format!("{k}={v}"));
            }
        }
        ResolvedBody::Multipart(parts) => {
            for part in parts {
                match &part.value {
                    ResolvedPartValue::Text(v) => {
                        arg("--form-string", &format!("{}={v}", part.name));
                    }
                    ResolvedPartValue::File {
                        path, content_type, ..
                    } => {
                        let mut v = format!("{}=@{}", part.name, path.display());
                        if let Some(ct) = content_type {
                            v.push_str(";type=");
                            v.push_str(ct);
                        }
                        arg("-F", &v);
                    }
                }
            }
        }
        ResolvedBody::Binary(path) => arg("--data-binary", &format!("@{}", path.display())),
    }
    let s = &req.settings;
    if !s.verify_tls {
        arg("-k", "");
    }
    if s.follow_redirects {
        arg("-L", "");
    }
    if s.timeout_ms > 0 {
        let secs = s.timeout_ms as f64 / 1000.0;
        arg("-m", &secs.to_string());
    }
    if let Some(proxy) = &s.proxy {
        arg("-x", proxy);
    }
    if let Some(cert) = &s.client_cert {
        arg("--cert", &cert.cert_path);
        arg("--key", &cert.key_path);
    }
    Snippet {
        text: out,
        warnings: vec![],
    }
}
