//! Requests as Kotlin OkHttp code.

use std::collections::BTreeSet;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, EffectiveSettings, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest,
    Snippet, WireAuth,
};

use crate::export::lit::{comment_text, mask_proxy_password};

const LANG: &str = "kotlin";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut imports = BTreeSet::from(["okhttp3.OkHttpClient", "okhttp3.Request"]);
    let mut comments = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported = |comment: &str, code: &str, key: &str, value: &str| {
        comments.push(format!("    // {}", comment_text(comment)));
        warnings.push(
            Diagnostic::new(code, comment)
                .arg("lang", LANG)
                .arg(key, value),
        );
    };

    let s = &req.settings;
    let mut client = vec!["OkHttpClient.Builder()".to_owned()];
    client.push(format!(".followRedirects({})", s.follow_redirects));
    if s.follow_redirects && s.max_redirects != EffectiveSettings::default().max_redirects {
        unsupported(
            "OkHttp follows up to 20 redirects; the redirect limit is not exported",
            "export.setting_unsupported",
            "setting",
            "max_redirects",
        );
    }
    if s.timeout_ms > 0 {
        imports.insert("java.util.concurrent.TimeUnit");
        client.push(format!(
            ".callTimeout({}, TimeUnit.MILLISECONDS)",
            s.timeout_ms
        ));
    }
    if !s.verify_tls {
        unsupported(
            "Turning off TLS verification needs a custom TrustManager; not exported",
            "export.setting_unsupported",
            "setting",
            "verify_tls",
        );
    }
    if let Some(proxy) = &s.proxy {
        unsupported(
            &format!(
                "The proxy {} is not exported; set it with OkHttpClient.Builder().proxy(...)",
                mask_proxy_password(proxy)
            ),
            "export.setting_unsupported",
            "setting",
            "proxy",
        );
    }
    if s.client_cert.is_some() {
        unsupported(
            "The client certificate is not exported; set it with sslSocketFactory(...)",
            "export.setting_unsupported",
            "setting",
            "client_cert",
        );
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { .. } => unsupported(
            "Digest auth is not supported by OkHttp; not exported",
            "export.auth_unsupported",
            "auth",
            "digest",
        ),
        WireAuth::AwsSigV4 { .. } => unsupported(
            "AWS Signature V4 auth is not supported by OkHttp; not exported",
            "export.auth_unsupported",
            "auth",
            "aws_sigv4",
        ),
    }
    client.push(".build()".into());

    let content_type = req
        .headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("content-type"))
        .map(|h| h.value.as_str());
    let media_type = |imports: &mut BTreeSet<&str>, ct: Option<&str>| match ct {
        Some(ct) => {
            imports.insert("okhttp3.MediaType.Companion.toMediaTypeOrNull");
            format!("{}.toMediaTypeOrNull()", lit(ct))
        }
        None => "null".to_owned(),
    };
    let body: Option<Vec<String>> = match &req.body {
        ResolvedBody::None => None,
        ResolvedBody::Raw { text, .. } => {
            imports.insert("okhttp3.RequestBody.Companion.toRequestBody");
            let mt = media_type(&mut imports, content_type);
            Some(vec![format!("{}.toRequestBody({mt})", lit(text))])
        }
        ResolvedBody::FormUrlencoded(fields) => {
            imports.insert("okhttp3.FormBody");
            let mut lines = vec!["FormBody.Builder()".to_owned()];
            for (k, v) in fields {
                lines.push(format!(".add({}, {})", lit(k), lit(v)));
            }
            lines.push(".build()".into());
            Some(lines)
        }
        ResolvedBody::Multipart(parts) => {
            imports.insert("okhttp3.MultipartBody");
            let mut lines = vec![
                "MultipartBody.Builder()".to_owned(),
                ".setType(MultipartBody.FORM)".to_owned(),
            ];
            for part in parts {
                lines.push(match &part.value {
                    ResolvedPartValue::Text(v) => {
                        format!(".addFormDataPart({}, {})", lit(&part.name), lit(v))
                    }
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => {
                        imports.insert("java.io.File");
                        imports.insert("okhttp3.RequestBody.Companion.asRequestBody");
                        let mt = media_type(&mut imports, content_type.as_deref());
                        format!(
                            ".addFormDataPart({}, {}, File({}).asRequestBody({mt}))",
                            lit(&part.name),
                            lit(file_name),
                            lit(&path.display().to_string())
                        )
                    }
                });
            }
            lines.push(".build()".into());
            Some(lines)
        }
        ResolvedBody::Binary(path) => {
            imports.insert("java.io.File");
            imports.insert("okhttp3.RequestBody.Companion.asRequestBody");
            let mt = media_type(&mut imports, content_type);
            Some(vec![format!(
                "File({}).asRequestBody({mt})",
                lit(&path.display().to_string())
            )])
        }
    };

    let params: Vec<KeyValue> = req
        .params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();
    let mut request = vec![
        "Request.Builder()".to_owned(),
        format!(".url({})", lit(&compose_url(&req.url, &params))),
    ];
    for h in &req.headers {
        request.push(format!(".addHeader({}, {})", lit(&h.name), lit(&h.value)));
    }
    let method = lit(&req.method);
    request.push(match (req.method.as_str(), &body) {
        (_, Some(_)) => format!(".method({method}, body)"),
        ("GET", None) => ".get()".to_owned(),
        ("HEAD", None) => ".head()".to_owned(),
        // OkHttp requires a body for these methods.
        ("POST" | "PUT" | "PATCH", None) => {
            imports.insert("okhttp3.RequestBody.Companion.toRequestBody");
            format!(".method({method}, ByteArray(0).toRequestBody())")
        }
        (_, None) => format!(".method({method}, null)"),
    });
    request.push(".build()".into());

    let mut text = String::new();
    for import in &imports {
        text.push_str(&format!("import {import}\n"));
    }
    text.push_str("\nfun main() {\n");
    for c in &comments {
        text.push_str(c);
        text.push('\n');
    }
    chain(&mut text, "client", &client);
    if let Some(body) = &body {
        chain(&mut text, "body", body);
    }
    chain(&mut text, "request", &request);
    text.push_str(concat!(
        "    client.newCall(request).execute().use { response ->\n",
        "        println(response.body?.string())\n",
        "    }\n",
        "}\n",
    ));
    Snippet { text, warnings }
}

/// `val <name> = <first>` followed by the builder calls, one per line.
fn chain(out: &mut String, name: &str, calls: &[String]) {
    out.push_str(&format!("    val {name} = "));
    for (i, call) in calls.iter().enumerate() {
        if i > 0 {
            out.push_str("\n        ");
        }
        out.push_str(call);
    }
    out.push('\n');
}

/// A Kotlin `"…"` literal; `$` is escaped so it never starts a template.
fn lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str(r"\n"),
            '\r' => out.push_str(r"\r"),
            '\t' => out.push_str(r"\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
