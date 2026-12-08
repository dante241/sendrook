//! Requests as C# `HttpClient` code (.NET 6+, top-level statements).

use std::collections::BTreeSet;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

use crate::export::lit::{comment_text, mask_proxy_password};

const LANG: &str = "csharp";

/// Headers .NET only accepts on `HttpContent.Headers`.
const CONTENT_HEADERS: [&str; 10] = [
    "allow",
    "content-disposition",
    "content-encoding",
    "content-language",
    "content-length",
    "content-location",
    "content-md5",
    "content-range",
    "content-type",
    "expires",
];

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut usings = BTreeSet::from(["System", "System.Net.Http"]);
    let mut lines = Vec::new();
    let mut warnings = Vec::new();

    let s = &req.settings;
    let mut handler = vec![format!("AllowAutoRedirect = {},", s.follow_redirects)];
    if s.follow_redirects {
        handler.push(format!("MaxAutomaticRedirections = {},", s.max_redirects));
    }
    if !s.verify_tls {
        handler.push(
            "ServerCertificateCustomValidationCallback = HttpClientHandler.DangerousAcceptAnyServerCertificateValidator,"
                .into(),
        );
    }
    if let Some(proxy) = &s.proxy {
        usings.insert("System.Net");
        handler.push(format!(
            "Proxy = new WebProxy({}),",
            lit(&mask_proxy_password(proxy))
        ));
        handler.push("UseProxy = true,".into());
    }
    if let Some(cert) = &s.client_cert {
        usings.insert("System.Security.Cryptography.X509Certificates");
        handler.push(format!(
            "ClientCertificates = {{ X509Certificate2.CreateFromPemFile({}, {}) }},",
            lit(&cert.cert_path),
            lit(&cert.key_path)
        ));
    }
    match &req.auth {
        WireAuth::None => {}
        WireAuth::Digest { username, .. } => {
            usings.insert("System.Net");
            handler.push(format!(
                "Credentials = new NetworkCredential({}, {}),",
                lit(username),
                lit("***")
            ));
        }
        WireAuth::AwsSigV4 { .. } => {
            let comment = "AWS Signature V4 auth is not supported by HttpClient; not exported";
            lines.push(format!("// {comment}"));
            warnings.push(
                Diagnostic::new("export.auth_unsupported", comment)
                    .arg("lang", LANG)
                    .arg("auth", "aws_sigv4"),
            );
        }
    }
    lines.push("var handler = new HttpClientHandler".into());
    lines.push("{".into());
    lines.extend(handler.into_iter().map(|l| format!("    {l}")));
    lines.push("};".into());
    lines.push("using var client = new HttpClient(handler);".into());
    if s.timeout_ms > 0 {
        lines.push(format!(
            "client.Timeout = TimeSpan.FromMilliseconds({});",
            s.timeout_ms
        ));
    }

    let params: Vec<KeyValue> = req
        .params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect();
    lines.push(format!(
        "using var request = new HttpRequestMessage(new HttpMethod({}), {});",
        lit(&req.method),
        lit(&compose_url(&req.url, &params))
    ));

    let content = match &req.body {
        ResolvedBody::None => None,
        ResolvedBody::Raw { text, .. } => {
            usings.insert("System.Text");
            Some(format!(
                "new ByteArrayContent(Encoding.UTF8.GetBytes({}))",
                lit(text)
            ))
        }
        ResolvedBody::FormUrlencoded(fields) => {
            usings.insert("System.Collections.Generic");
            lines.push("var form = new List<KeyValuePair<string, string>>".into());
            lines.push("{".into());
            for (k, v) in fields {
                lines.push(format!("    new({}, {}),", lit(k), lit(v)));
            }
            lines.push("};".into());
            Some("new FormUrlEncodedContent(form)".to_owned())
        }
        ResolvedBody::Multipart(parts) => {
            lines.push("var multipart = new MultipartFormDataContent();".into());
            for (i, part) in parts.iter().enumerate() {
                match &part.value {
                    ResolvedPartValue::Text(v) => lines.push(format!(
                        "multipart.Add(new StringContent({}), {});",
                        lit(v),
                        lit(&part.name)
                    )),
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => {
                        usings.insert("System.IO");
                        let var = format!("file{i}");
                        lines.push(format!(
                            "var {var} = new ByteArrayContent(File.ReadAllBytes({}));",
                            lit(&path.display().to_string())
                        ));
                        if let Some(ct) = content_type {
                            usings.insert("System.Net.Http.Headers");
                            lines.push(format!(
                                "{var}.Headers.ContentType = MediaTypeHeaderValue.Parse({});",
                                lit(ct)
                            ));
                        }
                        lines.push(format!(
                            "multipart.Add({var}, {}, {});",
                            lit(&part.name),
                            lit(file_name)
                        ));
                    }
                }
            }
            Some("multipart".to_owned())
        }
        ResolvedBody::Binary(path) => {
            usings.insert("System.IO");
            Some(format!(
                "new StreamContent(File.OpenRead({}))",
                lit(&path.display().to_string())
            ))
        }
    };
    if let Some(content) = &content {
        lines.push(format!("request.Content = {content};"));
    }
    let multipart = matches!(req.body, ResolvedBody::Multipart(_));
    for h in &req.headers {
        let name = h.name.to_ascii_lowercase();
        if !CONTENT_HEADERS.contains(&name.as_str()) {
            lines.push(format!(
                "request.Headers.TryAddWithoutValidation({}, {});",
                lit(&h.name),
                lit(&h.value)
            ));
        } else if multipart && name == "content-type" {
            // MultipartFormDataContent sets it with its own boundary.
        } else if content.is_some() {
            lines.push(format!("request.Content.Headers.Remove({});", lit(&h.name)));
            lines.push(format!(
                "request.Content.Headers.TryAddWithoutValidation({}, {});",
                lit(&h.name),
                lit(&h.value)
            ));
        } else {
            let comment = format!(
                "\"{}\" is a content header and the request has no body; not sent",
                h.name
            );
            lines.push(format!("// {}", comment_text(&comment)));
            warnings.push(
                Diagnostic::new("export.header_unsupported", comment)
                    .arg("lang", LANG)
                    .arg("name", &h.name),
            );
        }
    }
    lines.push("using var response = await client.SendAsync(request);".into());
    lines.push("Console.WriteLine(await response.Content.ReadAsStringAsync());".into());

    let mut text = String::new();
    for using in &usings {
        text.push_str(&format!("using {using};\n"));
    }
    text.push('\n');
    for line in lines {
        text.push_str(&line);
        text.push('\n');
    }
    Snippet { text, warnings }
}

/// A C# verbatim literal `@"…"`: only `"` is escaped (as `""`); nothing is interpolated.
fn lit(s: &str) -> String {
    format!("@\"{}\"", s.replace('"', "\"\""))
}
