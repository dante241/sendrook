//! Requests as curl command lines.

use sendrook_model::url::compose_url;
use sendrook_model::{
    KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use super::lit::{quote, single_quote};

/// A POSIX shell curl command sending `req`; auth secrets and the proxy password print as `***`.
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
            // The provider string is always quoted, as curl's documentation writes it.
            out.push_str(&if flag == "--aws-sigv4" {
                single_quote(value)
            } else {
                quote(value)
            });
        }
    };
    if req.method == "HEAD" {
        arg("-I", "");
    } else if req.method != "GET" || req.body != ResolvedBody::None {
        arg("-X", &req.method);
    }
    for h in &req.headers {
        arg("-H", &format!("{}: {}", h.name, h.value));
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => arg("--data-raw", text),
        ResolvedBody::FormUrlencoded(fields) => {
            let pairs: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", percent_encode(k), percent_encode(v)))
                .collect();
            arg("--data-raw", &pairs.join("&"));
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
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { username, .. } => {
            arg("--digest", "");
            arg("-u", &format!("{username}:***"));
        }
        WireAuth::AwsSigV4 {
            access_key,
            session_token,
            region,
            service,
            ..
        } => {
            arg("--aws-sigv4", &format!("aws:amz:{region}:{service}"));
            arg("-u", &format!("{access_key}:***"));
            if session_token.is_some() {
                arg("-H", "X-Amz-Security-Token: ***");
            }
        }
    }
    let s = &req.settings;
    if !s.verify_tls {
        arg("-k", "");
    }
    if s.follow_redirects {
        arg("-L", "");
        arg("--max-redirs", &s.max_redirects.to_string());
    }
    if s.timeout_ms > 0 {
        let secs = s.timeout_ms as f64 / 1000.0;
        arg("-m", &secs.to_string());
    }
    if let Some(proxy) = &s.proxy {
        arg("-x", &mask_proxy_password(proxy));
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

/// `--data-urlencode` style: everything but unreserved characters as `%XX`.
fn percent_encode(s: &str) -> String {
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

/// `scheme://user:pass@host` → `scheme://user:***@host`.
fn mask_proxy_password(proxy: &str) -> String {
    let start = proxy.find("://").map_or(0, |i| i + 3);
    let end = proxy[start..]
        .find(['/', '?', '#'])
        .map_or(proxy.len(), |i| start + i);
    let Some(at) = proxy[start..end].rfind('@').map(|i| start + i) else {
        return proxy.to_owned();
    };
    match proxy[start..at].find(':') {
        Some(colon) => format!("{}:***{}", &proxy[..start + colon], &proxy[at..]),
        None => proxy.to_owned(),
    }
}
