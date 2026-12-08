//! Requests as Go `net/http` code.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use sendrook_model::url::compose_url;
use sendrook_model::{
    Diagnostic, KeyValue, ResolvedBody, ResolvedPartValue, ResolvedRequest, Snippet, WireAuth,
};

const LANG: &str = "go-nethttp";

const CHECK: &str = "\tif err != nil {\n\t\tpanic(err)\n\t}\n";
/// `CHECK` one block deeper.
const CHECK_IN: &str = "\t\tif err != nil {\n\t\t\tpanic(err)\n\t\t}\n";

pub(crate) fn render(req: &ResolvedRequest) -> Snippet {
    let mut warnings = Vec::new();
    let mut notes = Vec::new();
    let mut imports = BTreeSet::from(["fmt", "io", "net/http"]);
    let mut body = String::new();

    let auth = match &req.auth {
        WireAuth::None => None,
        WireAuth::Digest { .. } => Some(("digest", "Digest")),
        WireAuth::AwsSigV4 { .. } => Some(("aws_sigv4", "AWS Signature V4")),
    };
    if let Some((auth, label)) = auth {
        notes.push(format!(
            "{label} auth is not supported by net/http: add the Authorization header by hand."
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

    // Request body.
    let mut content_type = None;
    let reader = match &req.body {
        ResolvedBody::None => "nil".to_owned(),
        ResolvedBody::Raw { text, .. } => {
            imports.insert("strings");
            format!("strings.NewReader({})", lit(text))
        }
        ResolvedBody::FormUrlencoded(fields) => {
            imports.insert("strings");
            if !has_header(req, "Content-Type") {
                content_type = Some(lit("application/x-www-form-urlencoded"));
            }
            format!("strings.NewReader({})", lit(&form_encode(fields)))
        }
        ResolvedBody::Multipart(parts) => {
            imports.extend(["bytes", "mime/multipart"]);
            body.push_str("\tbody := &bytes.Buffer{}\n\tform := multipart.NewWriter(body)\n");
            for part in parts {
                match &part.value {
                    ResolvedPartValue::Text(value) => {
                        let _ = writeln!(
                            body,
                            "\tif err := form.WriteField({}, {}); err != nil {{\n\t\tpanic(err)\n\t}}",
                            lit(&part.name),
                            lit(value)
                        );
                    }
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => {
                        imports.insert("os");
                        let _ = write!(
                            body,
                            "\t{{\n\t\tfile, err := os.Open({})\n{CHECK_IN}\t\tdefer file.Close()\n",
                            lit(&path.to_string_lossy()),
                        );
                        match content_type {
                            Some(ct) => {
                                imports.insert("net/textproto");
                                let disposition = format!(
                                    "form-data; name=\"{}\"; filename=\"{}\"",
                                    quote_escape(&part.name),
                                    quote_escape(file_name)
                                );
                                let _ = write!(
                                    body,
                                    "\t\theader := make(textproto.MIMEHeader)\n\t\theader.Set(\"Content-Disposition\", {})\n\t\theader.Set(\"Content-Type\", {})\n\t\tpart, err := form.CreatePart(header)\n",
                                    lit(&disposition),
                                    lit(ct)
                                );
                            }
                            None => {
                                let _ = writeln!(
                                    body,
                                    "\t\tpart, err := form.CreateFormFile({}, {})",
                                    lit(&part.name),
                                    lit(file_name)
                                );
                            }
                        }
                        body.push_str(CHECK_IN);
                        body.push_str(
                            "\t\tif _, err := io.Copy(part, file); err != nil {\n\t\t\tpanic(err)\n\t\t}\n\t}\n",
                        );
                    }
                }
            }
            body.push_str("\tif err := form.Close(); err != nil {\n\t\tpanic(err)\n\t}\n");
            if !has_header(req, "Content-Type") {
                content_type = Some("form.FormDataContentType()".to_owned());
            }
            "body".to_owned()
        }
        ResolvedBody::Binary(path) => {
            imports.insert("os");
            let _ = write!(
                body,
                "\tfile, err := os.Open({})\n{CHECK}\tdefer file.Close()\n",
                lit(&path.to_string_lossy())
            );
            "file".to_owned()
        }
    };

    let url = lit(&compose_url(&req.url, &params(req)));
    let _ = write!(
        body,
        "\treq, err := http.NewRequest({}, {url}, {reader})\n{CHECK}",
        lit(&req.method)
    );
    for h in &req.headers {
        if h.name.eq_ignore_ascii_case("Host") {
            let _ = writeln!(body, "\treq.Host = {}", lit(&h.value));
        } else {
            let _ = writeln!(
                body,
                "\treq.Header.Add({}, {})",
                lit(&h.name),
                lit(&h.value)
            );
        }
    }
    if let Some(ct) = content_type {
        let _ = writeln!(body, "\treq.Header.Set(\"Content-Type\", {ct})");
    }

    // Client.
    let s = &req.settings;
    let mut fields = Vec::new();
    if s.timeout_ms > 0 {
        imports.insert("time");
        fields.push(format!("Timeout: {} * time.Millisecond,", s.timeout_ms));
    }
    if !s.follow_redirects {
        fields.push(
            "CheckRedirect: func(req *http.Request, via []*http.Request) error {\n\t\t\treturn http.ErrUseLastResponse\n\t\t},"
                .to_owned(),
        );
    } else if s.max_redirects != 10 {
        fields.push(format!(
            "CheckRedirect: func(req *http.Request, via []*http.Request) error {{\n\t\t\tif len(via) >= {} {{\n\t\t\t\treturn fmt.Errorf(\"stopped after %d redirects\", len(via))\n\t\t\t}}\n\t\t\treturn nil\n\t\t}},",
            s.max_redirects
        ));
    }
    let mut transport = Vec::new();
    if let Some(proxy) = &s.proxy {
        imports.insert("net/url");
        let _ = write!(
            body,
            "\tproxyURL, err := url.Parse({})\n{CHECK}",
            lit(proxy)
        );
        transport.push("Proxy: http.ProxyURL(proxyURL),".to_owned());
    }
    let mut tls = Vec::new();
    if !s.verify_tls {
        tls.push("InsecureSkipVerify: true".to_owned());
    }
    if let Some(cert) = &s.client_cert {
        let _ = write!(
            body,
            "\tcert, err := tls.LoadX509KeyPair({}, {})\n{CHECK}",
            lit(&cert.cert_path),
            lit(&cert.key_path)
        );
        tls.push("Certificates: []tls.Certificate{cert}".to_owned());
    }
    if !tls.is_empty() {
        imports.insert("crypto/tls");
        if let Some(proxy) = transport.first_mut() {
            // gofmt aligns the values of adjacent keys.
            *proxy = proxy.replacen("Proxy: ", "Proxy:           ", 1);
        }
        transport.push(format!(
            "TLSClientConfig: &tls.Config{{{}}},",
            tls.join(", ")
        ));
    }
    if !transport.is_empty() {
        fields.push(format!(
            "Transport: &http.Transport{{\n\t\t\t{}\n\t\t}},",
            transport.join("\n\t\t\t")
        ));
    }
    if fields.is_empty() {
        body.push_str("\tclient := &http.Client{}\n");
    } else {
        body.push_str("\tclient := &http.Client{\n");
        for field in &fields {
            let _ = writeln!(body, "\t\t{field}");
        }
        body.push_str("\t}\n");
    }
    let _ = write!(
        body,
        "\tres, err := client.Do(req)\n{CHECK}\tdefer res.Body.Close()\n\tout, err := io.ReadAll(res.Body)\n{CHECK}\tfmt.Println(res.Status)\n\tfmt.Println(string(out))\n"
    );

    let mut text = String::from("package main\n\n");
    for note in &notes {
        let _ = writeln!(text, "// {note}");
    }
    if !notes.is_empty() {
        text.push('\n');
    }
    text.push_str("import (\n");
    for import in &imports {
        let _ = writeln!(text, "\t\"{import}\"");
    }
    let _ = write!(text, ")\n\nfunc main() {{\n{body}}}\n");
    Snippet { text, warnings }
}

fn params(req: &ResolvedRequest) -> Vec<KeyValue> {
    req.params
        .iter()
        .map(|(k, v)| KeyValue::new(k, v))
        .collect()
}

fn has_header(req: &ResolvedRequest, name: &str) -> bool {
    req.headers
        .iter()
        .any(|h| h.name.eq_ignore_ascii_case(name))
}

/// `\` and `"` escaped the way Go's `mime/multipart` writes them.
fn quote_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// `application/x-www-form-urlencoded` payload; keeps order and duplicate keys,
/// which `url.Values` would not.
fn form_encode(fields: &[(String, String)]) -> String {
    let encode = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'*' => {
                    out.push(char::from(b));
                }
                b' ' => out.push('+'),
                _ => {
                    let _ = write!(out, "%{b:02X}");
                }
            }
        }
        out
    };
    fields
        .iter()
        .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `s` as a Go literal: `"…"` when nothing needs escaping, a raw backtick string when it
/// holds no `` ` `` or control characters besides newline/tab, else `strconv.Quote` style.
fn lit(s: &str) -> String {
    let control = |c: char| c.is_control() && c != '\n' && c != '\t';
    let plain = !s.chars().any(|c| c == '"' || c == '\\' || c.is_control());
    if !plain && !s.contains('`') && !s.chars().any(control) {
        return format!("`{s}`");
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
            c if u32::from(c) < 0x80 && c.is_control() => {
                let _ = write!(out, "\\x{:02x}", u32::from(c));
            }
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
