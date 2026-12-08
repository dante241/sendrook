//! Requests as HTTPie (`http`) command lines.

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use crate::export::lit::{comment_text, mask_proxy_password, quote};

const LANG: &str = "httpie";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut comments = Vec::new();
    let mut warnings = Vec::new();
    let mut head = vec!["http".to_owned()];
    match &req.body {
        ResolvedBody::FormUrlencoded(_) => head.push("--form".into()),
        ResolvedBody::Multipart(_) => head.push("--multipart".into()),
        _ => {}
    }
    let s = &req.settings;
    if s.follow_redirects {
        head.push("--follow".into());
        head.push(format!("--max-redirects={}", s.max_redirects));
    }
    if !s.verify_tls {
        head.push("--verify=no".into());
    }
    if s.timeout_ms > 0 {
        head.push(format!("--timeout={}", s.timeout_ms as f64 / 1000.0));
    }
    if let Some(proxy) = &s.proxy {
        let proxy = mask_proxy_password(proxy);
        head.push(format!("--proxy={}", quote(&format!("http:{proxy}"))));
        head.push(format!("--proxy={}", quote(&format!("https:{proxy}"))));
    }
    if let Some(cert) = &s.client_cert {
        head.push(format!("--cert={}", quote(&cert.cert_path)));
        head.push(format!("--cert-key={}", quote(&cert.key_path)));
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { username, .. } => {
            head.push("-A digest".into());
            head.push(format!("-a {}", quote(&format!("{username}:***"))));
        }
        WireAuth::AwsSigV4 { .. } => {
            comments.push("# AWS Signature V4 auth is not supported by HTTPie".to_owned());
            warnings.push(
                Diagnostic::new(
                    "export.auth_unsupported",
                    "HTTPie cannot sign requests with AWS Signature V4",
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
    let url = quote(&compose_url(&req.url, &params));

    // `Name:` with no value drops the header in HTTPie; `Name;` sends it empty.
    let mut items: Vec<String> = req
        .headers
        .iter()
        .map(|h| match h.value.as_str() {
            "" => quote(&format!("{};", h.name)),
            v => quote(&format!("{}:{v}", h.name)),
        })
        .collect();
    // HTTPie reads items whose key starts with `-` as options unless they follow `--`.
    let mut dash_key = req.headers.iter().any(|h| h.name.starts_with('-'));
    let mut raw = None;
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => raw = Some(format!("--raw {}", quote(text))),
        ResolvedBody::FormUrlencoded(fields) => {
            for (k, v) in fields {
                dash_key |= k.starts_with('-');
                items.push(quote(&format!("{}={v}", item_key(k))));
            }
        }
        ResolvedBody::Multipart(parts) => {
            for part in parts {
                dash_key |= part.name.starts_with('-');
                let key = item_key(&part.name);
                items.push(match &part.value {
                    ResolvedPartValue::Text(v) => quote(&format!("{key}={v}")),
                    ResolvedPartValue::File {
                        path, content_type, ..
                    } => {
                        let mut v = format!("{key}@{}", path.display());
                        if let Some(ct) = content_type {
                            v.push_str(";type=");
                            v.push_str(ct);
                        }
                        quote(&v)
                    }
                });
            }
        }
        ResolvedBody::Binary(path) => {
            items.push(format!("< {}", quote(&path.display().to_string())))
        }
    }
    // HTTPie reads a dash-leading word as an option anywhere, so a method starting with
    // `-` needs the `--` that ends them; `--raw` is an option and goes before it.
    let method_dash = req.method.starts_with('-');
    if method_dash {
        head.extend(raw.take());
        head.push("--".into());
    }
    head.push(quote(&req.method));
    head.push(url);

    let mut text = String::new();
    for c in comments {
        text.push_str(&comment_text(&c));
        text.push('\n');
    }
    text.push_str(&head.join(" "));
    // `--raw` is an option, so it goes before the `--` that ends them.
    let items = if dash_key && !method_dash {
        raw.into_iter()
            .chain(std::iter::once("--".to_owned()))
            .chain(items)
            .collect()
    } else {
        items.into_iter().chain(raw).collect::<Vec<_>>()
    };
    for item in items {
        text.push_str(" \\\n  ");
        text.push_str(&item);
    }
    text.push('\n');
    Snippet { text, warnings }
}

/// A request-item key with HTTPie's separator characters escaped.
fn item_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for c in key.chars() {
        if matches!(c, '=' | ':' | '@' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}
