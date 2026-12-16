//! The context of a question: the request, its response and, on request, the body and
//! the error, every secret masked.

use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;
use sendrook_model::url::compose_url;
use sendrook_model::{
    AiAsk, Auth, Body, ConsoleEntry, ConsoleFilter, Id, PartValue, Request, RequestKind,
};

use sendrook_engine::assertions::mask_test;
use sendrook_engine::console_redact::{MASK, Secrets, headers};
use sendrook_engine::history_mask::{mask_json, mask_template};
use sendrook_engine::leaks::PATTERNS;
use sendrook_engine::{Engine, EngineError, ResponseSnapshot};

use crate::AI_BODY_LIMIT;

/// `(pattern, replacement)` masked only in text leaving the machine, before the leak
/// patterns: a whole PEM private key (its body too, `\n` escaped or not, up to the end
/// of a cut text) and the string value of a JSON field named like `private_key`.
const CONTEXT_PATTERNS: [(&str, &str); 2] = [
    (
        r"-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----[\s\S]*?(?:-----END (?:[A-Z]+ )?PRIVATE KEY-----|\z)",
        MASK,
    ),
    (
        r#"(?i)("[a-z0-9_-]*private[_-]?key"\s*:\s*")(?:[^"\\]|\\.)*""#,
        "${1}***\"",
    ),
];

/// One regex per pattern with its replacement; the patterns are constants checked by
/// the leak tests.
static LEAKS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    CONTEXT_PATTERNS
        .into_iter()
        .chain(PATTERNS.iter().map(|(_, pattern)| (*pattern, MASK)))
        .filter_map(|(pattern, with)| Regex::new(pattern).ok().map(|r| (r, with)))
        .collect()
});

/// The masked context text of `ask` and how many values were masked (the number of
/// `***` in the text).
pub(crate) async fn build(engine: &Engine, ask: &AiAsk) -> Result<(String, u32), EngineError> {
    let mut out = String::new();
    if let Some(id) = ask.request_id {
        let mut request = engine.request(id).await?.request;
        mask_template(&mut request);
        write_request(&mut out, &request);
    }
    if let Some(id) = ask.snapshot_id {
        let snapshot = engine.response_snapshot(id)?;
        let mut secrets = Secrets::of(snapshot.secrets());
        let (head, _) = headers(snapshot.headers(), &mut secrets);
        write_response(&mut out, &snapshot, &head);
        if ask.include_body {
            let snapshot = std::sync::Arc::clone(&snapshot);
            let known = secrets.clone();
            let body = engine
                .blocking(move || body_text(&snapshot, &known))
                .await??;
            section(&mut out, "Body:");
            out.push_str(&body);
        }
        if ask.include_error {
            write_failed_tests(&mut out, &snapshot, &secrets);
        }
    }
    if ask.include_error
        && let Some(id) = ask.request_id
        && let Some(entry) = latest_failure(engine, id)
    {
        write_error(&mut out, &entry);
    }
    let (text, _) = mask_leaks(out.trim_end());
    let masked = u32::try_from(text.matches(MASK).count()).unwrap_or(u32::MAX);
    Ok((text, masked))
}

/// `text` with every leak pattern match replaced by `***`, and the count replaced.
pub(crate) fn mask_leaks(text: &str) -> (String, u32) {
    let mut out = text.to_owned();
    let mut count = 0u32;
    for (regex, with) in LEAKS.iter() {
        let hits = regex.find_iter(&out).count();
        if hits > 0 {
            count += u32::try_from(hits).unwrap_or(u32::MAX);
            out = regex.replace_all(&out, *with).into_owned();
        }
    }
    (out, count)
}

/// Starts section `label` on its own line, a blank line after the previous one.
fn section(out: &mut String, label: &str) {
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(label);
    out.push('\n');
}

/// `Request:` — the masked draft: kind, name, method and URL; HTTP and GraphQL add
/// headers, auth and body.
fn write_request(out: &mut String, request: &Request) {
    section(out, "Request:");
    let url = compose_url(&request.url, &request.params);
    if !matches!(request.kind, RequestKind::Http | RequestKind::Graphql) {
        let kind = serde_json::to_value(request.kind)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        let _ = write!(out, "{kind} {}\n{url}", request.name);
        return;
    }
    let _ = write!(out, "{}\n{} {url}", request.name, request.method);
    for h in request.headers.iter().filter(|h| h.enabled) {
        let _ = write!(out, "\n{}: {}", h.key, h.value);
    }
    let mut auth = request.auth.clone();
    if let Auth::Plugin(plugin) = &mut auth {
        // A plugin's fields hold whatever it asks for, secrets included; only the
        // variable references (`{{…}}`) are kept.
        for value in plugin.fields.values_mut() {
            if !value.trim().is_empty() && !value.contains("{{") {
                *value = MASK.to_owned();
            }
        }
    }
    if !matches!(auth, Auth::Inherit | Auth::None)
        && let Ok(auth) = serde_json::to_string(&auth)
    {
        let _ = write!(out, "\nAuth: {auth}");
    }
    if let Some(body) = request_body(&request.body) {
        out.push_str("\n\n");
        out.push_str(&body);
    }
}

/// The text of a draft body; `None` without one.
fn request_body(body: &Body) -> Option<String> {
    let text = match body {
        Body::None => return None,
        Body::Raw { text, .. } => text.clone(),
        Body::FormUrlencoded { fields, .. } => (fields.iter().filter(|f| f.enabled))
            .map(|f| format!("{}={}", f.key, f.value))
            .collect::<Vec<_>>()
            .join("&"),
        Body::Multipart { parts, .. } => (parts.iter().filter(|p| p.enabled))
            .map(|p| match &p.value {
                PartValue::Text { value, .. } => format!("{}={value}", p.name),
                PartValue::File { path, .. } => format!("{}=@{path}", p.name),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Body::Binary { path, .. } => format!("[binary body from {path}]"),
        Body::Graphql {
            query, variables, ..
        } if variables.trim().is_empty() => query.clone(),
        Body::Graphql {
            query, variables, ..
        } => format!("{query}\nVariables: {variables}"),
    };
    Some(text)
}

/// `Response:` — status, reason, size of the body as received and the masked headers.
fn write_response(out: &mut String, snapshot: &ResponseSnapshot, head: &[(String, String)]) {
    section(out, "Response:");
    let _ = write!(
        out,
        "{} {}\nSize: {} bytes",
        snapshot.status(),
        snapshot.reason(),
        snapshot.received()
    );
    for (name, value) in head {
        let _ = write!(out, "\n{name}: {value}");
    }
}

/// The body for the context: binary as one line; text up to [`AI_BODY_LIMIT`] bytes
/// with known secrets and sensitive JSON fields masked, then `[truncated]` when cut.
fn body_text(snapshot: &ResponseSnapshot, secrets: &Secrets) -> Result<String, EngineError> {
    let len = snapshot.len();
    if !snapshot.is_text() {
        return Ok(format!("[binary body, {len} bytes]"));
    }
    // Read past the limit by the longest secret, so a secret across the cut is
    // still found whole before the text is cut.
    let reach = AI_BODY_LIMIT + secrets.longest();
    let mut bytes = snapshot.read(0, reach as u64)?;
    if let Some(clean) = secrets.scrub_bytes(&bytes) {
        bytes = clean;
    }
    if let Some(clean) = mask_json(&bytes, true) {
        bytes = clean;
    }
    let cut = len > AI_BODY_LIMIT as u64 || bytes.len() > AI_BODY_LIMIT;
    bytes.truncate(AI_BODY_LIMIT);
    // A character split by the cut is dropped, not shown as a replacement.
    if let Err(e) = std::str::from_utf8(&bytes)
        && e.error_len().is_none()
    {
        bytes.truncate(e.valid_up_to());
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    // Replacement characters of invalid bytes may lengthen the text past the limit.
    while text.len() > AI_BODY_LIMIT {
        text.pop();
    }
    if cut {
        text.push_str("\n[truncated]");
    }
    Ok(text)
}

/// `Failed tests:` — the failed tests of the send, masked; nothing when all passed.
fn write_failed_tests(out: &mut String, snapshot: &ResponseSnapshot, secrets: &Secrets) {
    let mut failed = snapshot.tests().iter().filter(|t| !t.passed).peekable();
    if failed.peek().is_none() {
        return;
    }
    section(out, "Failed tests:");
    let mut first = true;
    for test in failed {
        let mut test = test.clone();
        mask_test(&mut test, secrets);
        if !first {
            out.push('\n');
        }
        first = false;
        let _ = write!(out, "- {}", test.name);
        if let Some(error) = &test.error {
            let _ = write!(out, ": {error}");
        }
    }
}

/// The newest console entry of `request_id`, when its send failed.
fn latest_failure(engine: &Engine, request_id: Id) -> Option<ConsoleEntry> {
    let latest = (engine.console_list(ConsoleFilter::default()).entries)
        .into_iter()
        .find(|e| e.request_id == request_id)?;
    latest.error_code.as_ref()?;
    engine.console_get(latest.id).ok()
}

/// `Sent:` and `Error:` of a failed send, from its (already masked) console entry.
fn write_error(out: &mut String, entry: &ConsoleEntry) {
    if let Some(sent) = &entry.sent {
        section(out, "Sent:");
        let _ = write!(out, "{} {}", sent.method, sent.url);
        for h in &sent.headers {
            let _ = write!(out, "\n{}: {}", h.name, h.value);
        }
    }
    if let Some(error) = &entry.error {
        section(out, "Error:");
        let _ = write!(out, "{}: {}", error.code, error.message);
    }
}

#[cfg(test)]
mod tests;
