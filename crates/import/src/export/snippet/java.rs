//! Requests as Java `java.net.http.HttpClient` code (JDK 11+).

use std::collections::BTreeSet;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

const LANG: &str = "java";

/// Headers `java.net.http` refuses to set (`jdk.httpclient.allowRestrictedHeaders`).
const RESTRICTED: [&str; 5] = ["connection", "content-length", "expect", "host", "upgrade"];

/// Multipart boundary of hand-built form bodies.
const BOUNDARY: &str = "SendrookFormBoundary7MA4YWxkTrZu0gW";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut imports = BTreeSet::from([
        "java.net.URI",
        "java.net.http.HttpClient",
        "java.net.http.HttpRequest",
        "java.net.http.HttpResponse",
    ]);
    let mut comments = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported = |comment: String, code: &str, key: &str, value: &str| {
        warnings.push(
            Diagnostic::new(code, comment.clone())
                .arg("lang", LANG)
                .arg(key, value),
        );
        comments.push(format!("// {comment}"));
    };

    let s = &req.settings;
    let mut setup = Vec::new();
    let mut client = vec!["HttpClient.newBuilder()".to_owned()];
    if s.follow_redirects {
        // Read when the client class loads, so it must come first.
        setup.push(format!(
            "System.setProperty(\"jdk.httpclient.redirects.retrylimit\", \"{}\");",
            s.max_redirects
        ));
        client.push(".followRedirects(HttpClient.Redirect.NORMAL)".into());
    }
    client.push(".build()".into());
    if !s.verify_tls {
        unsupported(
            "Turning off TLS verification needs a custom SSLContext; not exported".into(),
            "export.setting_unsupported",
            "setting",
            "verify_tls",
        );
    }
    if s.proxy.is_some() {
        unsupported(
            "The proxy is not exported; set it with HttpClient.newBuilder().proxy(...)".into(),
            "export.setting_unsupported",
            "setting",
            "proxy",
        );
    }
    if s.client_cert.is_some() {
        unsupported(
            "The client certificate is not exported; set it with .sslContext(...)".into(),
            "export.setting_unsupported",
            "setting",
            "client_cert",
        );
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { .. } => unsupported(
            "Digest auth is not supported by java.net.http; not exported".into(),
            "export.auth_unsupported",
            "auth",
            "digest",
        ),
        WireAuth::AwsSigV4 { .. } => unsupported(
            "AWS Signature V4 auth is not supported by java.net.http; not exported".into(),
            "export.auth_unsupported",
            "auth",
            "aws_sigv4",
        ),
    }

    let params: Vec<KeyValue> = req
        .params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();
    let mut request = vec![
        "HttpRequest.newBuilder()".to_owned(),
        format!(".uri(URI.create({}))", lit(&compose_url(&req.url, &params))),
    ];
    let multipart = matches!(req.body, ResolvedBody::Multipart(_));
    for h in &req.headers {
        if RESTRICTED.contains(&h.name.to_ascii_lowercase().as_str()) {
            unsupported(
                format!(
                    "\"{}\" is a restricted header in java.net.http and is not sent",
                    h.name
                ),
                "export.header_unsupported",
                "name",
                &h.name,
            );
        } else if !(multipart && h.name.eq_ignore_ascii_case("content-type")) {
            request.push(format!(".header({}, {})", lit(&h.name), lit(&h.value)));
        }
    }
    let mut body_lines = Vec::new();
    let publisher = match &req.body {
        ResolvedBody::None => "HttpRequest.BodyPublishers.noBody()".to_owned(),
        ResolvedBody::Raw { text, .. } => {
            format!("HttpRequest.BodyPublishers.ofString({})", lit(text))
        }
        ResolvedBody::FormUrlencoded(fields) => {
            let data: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
                .collect();
            format!(
                "HttpRequest.BodyPublishers.ofString({})",
                lit(&data.join("&"))
            )
        }
        ResolvedBody::Multipart(parts) => {
            imports.insert("java.io.ByteArrayOutputStream");
            imports.insert("java.nio.charset.StandardCharsets");
            let write = |lines: &mut Vec<String>, s: &str| {
                lines.push(format!(
                    "body.writeBytes({}.getBytes(StandardCharsets.UTF_8));",
                    lit(s)
                ));
            };
            body_lines.push("ByteArrayOutputStream body = new ByteArrayOutputStream();".into());
            for part in parts {
                let name = disposition_value(&part.name);
                match &part.value {
                    ResolvedPartValue::Text(v) => {
                        write(
                            &mut body_lines,
                            &format!(
                                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n"
                            ),
                        );
                        write(&mut body_lines, v);
                    }
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => {
                        imports.insert("java.nio.file.Files");
                        imports.insert("java.nio.file.Path");
                        let ct = content_type
                            .as_deref()
                            .unwrap_or("application/octet-stream");
                        write(
                            &mut body_lines,
                            &format!(
                                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\nContent-Type: {ct}\r\n\r\n",
                                disposition_value(file_name)
                            ),
                        );
                        body_lines.push(format!(
                            "body.writeBytes(Files.readAllBytes(Path.of({})));",
                            lit(&path.display().to_string())
                        ));
                    }
                }
                write(&mut body_lines, "\r\n");
            }
            write(&mut body_lines, &format!("--{BOUNDARY}--\r\n"));
            request.push(format!(
                ".header(\"Content-Type\", {})",
                lit(&format!("multipart/form-data; boundary={BOUNDARY}"))
            ));
            "HttpRequest.BodyPublishers.ofByteArray(body.toByteArray())".to_owned()
        }
        ResolvedBody::Binary(path) => {
            imports.insert("java.nio.file.Path");
            format!(
                "HttpRequest.BodyPublishers.ofFile(Path.of({}))",
                lit(&path.display().to_string())
            )
        }
    };
    if req.method == "GET" && req.body == ResolvedBody::None {
        request.push(".GET()".into());
    } else {
        request.push(format!(".method({}, {publisher})", lit(&req.method)));
    }
    if s.timeout_ms > 0 {
        imports.insert("java.time.Duration");
        request.push(format!(".timeout(Duration.ofMillis({}))", s.timeout_ms));
    }
    request.push(".build()".into());

    let mut text = String::new();
    for import in &imports {
        text.push_str(&format!("import {import};\n"));
    }
    text.push_str(concat!(
        "\npublic class Main {\n",
        "    public static void main(String[] args) throws Exception {\n",
    ));
    for line in comments.iter().chain(&setup) {
        text.push_str("        ");
        text.push_str(line);
        text.push('\n');
    }
    chain(&mut text, "HttpClient client", &client);
    for line in &body_lines {
        text.push_str("        ");
        text.push_str(line);
        text.push('\n');
    }
    chain(&mut text, "HttpRequest request", &request);
    text.push_str(concat!(
        "        HttpResponse<String> response =\n",
        "            client.send(request, HttpResponse.BodyHandlers.ofString());\n",
        "        System.out.println(response.body());\n",
        "    }\n",
        "}\n",
    ));
    Snippet { text, warnings }
}

/// `<decl> = <first>` followed by the builder calls, one per line.
fn chain(out: &mut String, decl: &str, calls: &[String]) {
    out.push_str(&format!("        {decl} = "));
    for (i, call) in calls.iter().enumerate() {
        if i > 0 {
            out.push_str("\n            ");
        }
        out.push_str(call);
    }
    out.push_str(";\n");
}

/// A `Content-Disposition` quoted-string value (`"` and line breaks percent-encoded).
fn disposition_value(s: &str) -> String {
    s.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// A Java `"…"` literal; never `\u000a`-style escapes for line breaks (they end the line).
fn lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str(r"\\"),
            '"' => out.push_str("\\\""),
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
