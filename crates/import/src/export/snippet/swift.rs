//! Requests as Swift `URLSession` code.

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, EffectiveSettings, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest,
    Snippet, WireAuth,
};

const LANG: &str = "swift";

/// Multipart boundary of hand-built form bodies.
const BOUNDARY: &str = "SendrookFormBoundary7MA4YWxkTrZu0gW";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut lines = Vec::new();
    let mut warnings = Vec::new();
    let mut unsupported = |comment: &str, code: &str, key: &str, value: &str| {
        lines.push(format!("// {comment}"));
        warnings.push(
            Diagnostic::new(code, comment)
                .arg("lang", LANG)
                .arg(key, value),
        );
    };

    let s = &req.settings;
    if s.follow_redirects && s.max_redirects != EffectiveSettings::default().max_redirects {
        unsupported(
            "URLSession has its own redirect limit; the redirect limit is not exported",
            "export.setting_unsupported",
            "setting",
            "max_redirects",
        );
    }
    if !s.verify_tls {
        unsupported(
            "Turning off TLS verification needs a URLSessionDelegate; not exported",
            "export.setting_unsupported",
            "setting",
            "verify_tls",
        );
    }
    if s.proxy.is_some() {
        unsupported(
            "The proxy is not exported; set it in URLSessionConfiguration.connectionProxyDictionary",
            "export.setting_unsupported",
            "setting",
            "proxy",
        );
    }
    if s.client_cert.is_some() {
        unsupported(
            "The client certificate is not exported; answer the challenge in a URLSessionDelegate",
            "export.setting_unsupported",
            "setting",
            "client_cert",
        );
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { .. } => unsupported(
            "Digest auth needs a URLSessionDelegate answering the challenge; not exported",
            "export.auth_unsupported",
            "auth",
            "digest",
        ),
        WireAuth::AwsSigV4 { .. } => unsupported(
            "AWS Signature V4 auth is not supported by URLSession; not exported",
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
    lines.push(format!(
        "var request = URLRequest(url: URL(string: {})!)",
        lit(&compose_url(&req.url, &params))
    ));
    lines.push(format!("request.httpMethod = {}", lit(&req.method)));
    if s.timeout_ms > 0 {
        lines.push(format!(
            "request.timeoutInterval = {}",
            s.timeout_ms as f64 / 1000.0
        ));
    }
    let multipart = matches!(req.body, ResolvedBody::Multipart(_));
    for h in &req.headers {
        if !(multipart && h.name.eq_ignore_ascii_case("content-type")) {
            lines.push(format!(
                "request.addValue({}, forHTTPHeaderField: {})",
                lit(&h.value),
                lit(&h.name)
            ));
        }
    }
    match &req.body {
        ResolvedBody::None => {}
        ResolvedBody::Raw { text, .. } => {
            lines.push(format!("request.httpBody = Data({}.utf8)", lit(text)));
        }
        ResolvedBody::FormUrlencoded(fields) => {
            let data: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
                .collect();
            lines.push(format!(
                "request.httpBody = Data({}.utf8)",
                lit(&data.join("&"))
            ));
        }
        ResolvedBody::Multipart(parts) => {
            let append = |lines: &mut Vec<String>, s: &str| {
                lines.push(format!("body.append(Data({}.utf8))", lit(s)));
            };
            lines.push("var body = Data()".into());
            for part in parts {
                let name = disposition_value(&part.name);
                match &part.value {
                    ResolvedPartValue::Text(v) => {
                        append(
                            &mut lines,
                            &format!(
                                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n"
                            ),
                        );
                        append(&mut lines, v);
                    }
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => {
                        let ct = content_type
                            .as_deref()
                            .unwrap_or("application/octet-stream");
                        append(
                            &mut lines,
                            &format!(
                                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{}\"\r\nContent-Type: {ct}\r\n\r\n",
                                disposition_value(file_name)
                            ),
                        );
                        lines.push(format!(
                            "body.append(try Data(contentsOf: URL(fileURLWithPath: {})))",
                            lit(&path.display().to_string())
                        ));
                    }
                }
                append(&mut lines, "\r\n");
            }
            append(&mut lines, &format!("--{BOUNDARY}--\r\n"));
            lines.push(format!(
                "request.setValue({}, forHTTPHeaderField: \"Content-Type\")",
                lit(&format!("multipart/form-data; boundary={BOUNDARY}"))
            ));
            lines.push("request.httpBody = body".into());
        }
        ResolvedBody::Binary(path) => lines.push(format!(
            "request.httpBody = try Data(contentsOf: URL(fileURLWithPath: {}))",
            lit(&path.display().to_string())
        )),
    }

    let mut text = String::from(concat!(
        "import Foundation\n",
        "#if canImport(FoundationNetworking)\n",
        "import FoundationNetworking\n",
        "#endif\n",
    ));
    if !s.follow_redirects {
        text.push_str(concat!(
            "\n",
            "final class NoRedirects: NSObject, URLSessionTaskDelegate {\n",
            "    func urlSession(\n",
            "        _ session: URLSession, task: URLSessionTask,\n",
            "        willPerformHTTPRedirection response: HTTPURLResponse,\n",
            "        newRequest request: URLRequest,\n",
            "        completionHandler: @escaping (URLRequest?) -> Void\n",
            "    ) {\n",
            "        completionHandler(nil)\n",
            "    }\n",
            "}\n",
        ));
    }
    text.push('\n');
    for line in lines {
        text.push_str(&line);
        text.push('\n');
    }
    text.push('\n');
    text.push_str(if s.follow_redirects {
        "let session = URLSession.shared\n"
    } else {
        "let session = URLSession(configuration: .default, delegate: NoRedirects(), delegateQueue: nil)\n"
    });
    text.push_str(concat!(
        "let done = DispatchSemaphore(value: 0)\n",
        "session.dataTask(with: request) { data, _, error in\n",
        "    if let error = error {\n",
        "        print(error)\n",
        "    } else if let data = data {\n",
        "        print(String(decoding: data, as: UTF8.self))\n",
        "    }\n",
        "    done.signal()\n",
        "}.resume()\n",
        "done.wait()\n",
    ));
    Snippet { text, warnings }
}

/// A `Content-Disposition` quoted-string value (`"` and line breaks percent-encoded).
fn disposition_value(s: &str) -> String {
    s.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// A Swift `"…"` literal; `\` is always escaped, so `\(` never interpolates.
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
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", u32::from(c))),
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
