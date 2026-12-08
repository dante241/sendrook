//! Requests as PHP ext-curl code (`curl_setopt_array`).

use sendrook_model::url::compose_url;
use sendrook_model::{
    KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let params: Vec<KeyValue> = req
        .params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();
    let mut opts = vec![format!(
        "CURLOPT_URL => {}",
        lit(&compose_url(&req.url, &params))
    )];
    match req.method.as_str() {
        "GET" if req.body == ResolvedBody::None => {}
        // A custom HEAD would wait for a body that never comes.
        "HEAD" => opts.push("CURLOPT_NOBODY => true".into()),
        m => opts.push(format!("CURLOPT_CUSTOMREQUEST => {}", lit(m))),
    }
    if !req.headers.is_empty() {
        let mut h = "CURLOPT_HTTPHEADER => [\n".to_owned();
        for header in &req.headers {
            h.push_str(&format!(
                "        {},\n",
                lit(&format!("{}: {}", header.name, header.value))
            ));
        }
        h.push_str("    ]");
        opts.push(h);
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => opts.push(format!("CURLOPT_POSTFIELDS => {}", lit(text))),
        ResolvedBody::FormUrlencoded(fields) => {
            // A pre-encoded string keeps the order and duplicate keys (an array would not).
            let data: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
                .collect();
            opts.push(format!("CURLOPT_POSTFIELDS => {}", lit(&data.join("&"))));
        }
        ResolvedBody::Multipart(parts) => {
            let mut p = "CURLOPT_POSTFIELDS => [\n".to_owned();
            for part in parts {
                let value = match &part.value {
                    ResolvedPartValue::Text(v) => lit(v),
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => format!(
                        "new CURLFile({}, {}, {})",
                        lit(&path.display().to_string()),
                        content_type.as_deref().map_or("''".to_owned(), lit),
                        lit(file_name)
                    ),
                };
                p.push_str(&format!("        {} => {value},\n", lit(&part.name)));
            }
            p.push_str("    ]");
            opts.push(p);
        }
        ResolvedBody::Binary(path) => opts.push(format!(
            "CURLOPT_POSTFIELDS => file_get_contents({})",
            lit(&path.display().to_string())
        )),
    }
    opts.push("CURLOPT_RETURNTRANSFER => true".into());
    let s = &req.settings;
    if s.follow_redirects {
        opts.push("CURLOPT_FOLLOWLOCATION => true".into());
        opts.push(format!("CURLOPT_MAXREDIRS => {}", s.max_redirects));
    }
    if !s.verify_tls {
        opts.push("CURLOPT_SSL_VERIFYPEER => false".into());
        opts.push("CURLOPT_SSL_VERIFYHOST => 0".into());
    }
    if s.timeout_ms > 0 {
        opts.push(format!("CURLOPT_TIMEOUT_MS => {}", s.timeout_ms));
    }
    if let Some(proxy) = &s.proxy {
        opts.push(format!("CURLOPT_PROXY => {}", lit(proxy)));
    }
    if let Some(cert) = &s.client_cert {
        opts.push(format!("CURLOPT_SSLCERT => {}", lit(&cert.cert_path)));
        opts.push(format!("CURLOPT_SSLKEY => {}", lit(&cert.key_path)));
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { username, .. } => {
            opts.push("CURLOPT_HTTPAUTH => CURLAUTH_DIGEST".into());
            opts.push(format!(
                "CURLOPT_USERPWD => {}",
                lit(&format!("{username}:***"))
            ));
        }
        WireAuth::AwsSigV4 {
            access_key,
            region,
            service,
            ..
        } => {
            // PHP 8.2+ (libcurl 7.75+).
            opts.push(format!(
                "CURLOPT_AWS_SIGV4 => {}",
                lit(&format!("aws:amz:{region}:{service}"))
            ));
            opts.push(format!(
                "CURLOPT_USERPWD => {}",
                lit(&format!("{access_key}:***"))
            ));
        }
    }

    let mut text = "<?php\n\n$ch = curl_init();\ncurl_setopt_array($ch, [\n".to_owned();
    for opt in opts {
        text.push_str("    ");
        text.push_str(&opt);
        text.push_str(",\n");
    }
    text.push_str(concat!(
        "]);\n",
        "$response = curl_exec($ch);\n",
        "if ($response === false) {\n",
        "    fwrite(STDERR, curl_error($ch) . PHP_EOL);\n",
        "} else {\n",
        "    echo $response;\n",
        "}\n",
        "curl_close($ch);\n",
    ));
    Snippet {
        text,
        warnings: vec![],
    }
}

/// A PHP single-quoted literal: only `\` and `'` are escaped; binary safe.
fn lit(s: &str) -> String {
    format!("'{}'", s.replace('\\', r"\\").replace('\'', r"\'"))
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
