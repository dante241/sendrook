//! A reply split into text, code and artifact segments, and the check of each
//! artifact. Pure.

use regex::RegexBuilder;
use sendrook_model::{
    AiArtifact, AiArtifactKind, AiSegment, AssertOp, AssertTarget, Assertion, Diagnostic,
};
use serde_json_path::JsonPath;

use sendrook_engine::EngineError;
use sendrook_engine::assertions::REGEX_SIZE_LIMIT;

/// Most artifacts one reply yields; later artifact fences stay code.
const MAX_ARTIFACTS: usize = 5;

/// Most assertion rows one artifact may propose.
const MAX_ASSERTIONS: usize = 50;

const FENCE: &str = "```";

/// Segments of reply `text`: fenced blocks by language, artifacts not yet checked.
pub fn parse(text: &str) -> Vec<AiSegment> {
    let mut segments = Vec::new();
    let mut artifacts = 0;
    let mut pos = 0;
    while let Some(fence) = next_fence(text, pos) {
        push_text(&mut segments, &text[pos..fence.start]);
        let body = &text[fence.body.0..fence.body.1];
        match artifact_kind(fence.lang) {
            Some(kind) if artifacts < MAX_ARTIFACTS => {
                artifacts += 1;
                segments.push(AiSegment::Artifact(Box::new(AiArtifact {
                    kind,
                    raw: body.to_owned(),
                    copy_text: body.to_owned(),
                    request: None,
                    assertions: Vec::new(),
                    results: Vec::new(),
                    script: None,
                    problems: Vec::new(),
                })));
            }
            _ => segments.push(AiSegment::Code {
                lang: fence.lang.to_owned(),
                text: body.to_owned(),
            }),
        }
        pos = fence.end;
    }
    push_text(&mut segments, &text[pos..]);
    segments
}

/// Checks `seg` by its kind; each problem becomes an `ai.invalid_output` diagnostic.
pub fn check(seg: &mut AiArtifact) {
    let outcome = match seg.kind {
        AiArtifactKind::Request => check_request(seg),
        AiArtifactKind::Assertions => check_assertions(seg),
        AiArtifactKind::Test => check_test(seg),
    };
    if let Err(reason) = outcome {
        seg.problems.push(invalid(seg.kind, reason));
    }
}

/// A closed fence: where its opening line starts, its body range (without the newline
/// before the closing line) and where its closing line ends.
struct Fence<'a> {
    start: usize,
    lang: &'a str,
    body: (usize, usize),
    end: usize,
}

/// The first closed fence whose opening line starts at or after `from`; `None` when
/// none is left or the next one is never closed.
fn next_fence(text: &str, from: usize) -> Option<Fence<'_>> {
    let start = line_starts(text, from).find(|&i| text[i..].starts_with(FENCE))?;
    let open_end = start + text[start..].find('\n')?;
    let lang = text[start + FENCE.len()..open_end].trim();
    let body_start = open_end + 1;
    let close = line_starts(text, body_start).find(|&i| line_at(text, i).trim_end() == FENCE)?;
    let body_end = if close > body_start { close - 1 } else { close };
    Some(Fence {
        start,
        lang,
        body: (body_start, body_end),
        end: close + line_at(text, close).len(),
    })
}

/// Byte offsets of the line starts at or after `from` (`from` itself is a line start).
fn line_starts(text: &str, from: usize) -> impl Iterator<Item = usize> + '_ {
    std::iter::once(from)
        .chain(
            text[from..]
                .match_indices('\n')
                .map(move |(i, _)| from + i + 1),
        )
        .filter(move |&i| i < text.len())
}

/// The line starting at `start`, without its newline.
fn line_at(text: &str, start: usize) -> &str {
    let rest = &text[start..];
    rest.find('\n').map_or(rest, |end| &rest[..end])
}

/// Adds `text` unless it is only whitespace between two fences.
fn push_text(segments: &mut Vec<AiSegment>, text: &str) {
    if !text.trim().is_empty() {
        segments.push(AiSegment::Text {
            text: text.to_owned(),
        });
    }
}

fn artifact_kind(lang: &str) -> Option<AiArtifactKind> {
    match lang {
        "sendrook-request" => Some(AiArtifactKind::Request),
        "sendrook-assertions" => Some(AiArtifactKind::Assertions),
        "sendrook-test" => Some(AiArtifactKind::Test),
        _ => None,
    }
}

fn check_request(seg: &mut AiArtifact) -> Result<(), String> {
    let (request, _) =
        sendrook_import::curl::parse_request(&seg.raw).map_err(|_| "curl".to_owned())?;
    seg.request = Some(request);
    Ok(())
}

fn check_assertions(seg: &mut AiArtifact) -> Result<(), String> {
    let rows: Vec<Assertion> = serde_json::from_str(&seg.raw).map_err(|_| "json".to_owned())?;
    if rows.len() > MAX_ASSERTIONS {
        return Err("too_many".to_owned());
    }
    if let Some(i) = rows.iter().position(|row| !row_valid(row)) {
        return Err(format!("row[{i}]"));
    }
    // Serializing rows just deserialized cannot fail; Copy falls back to the raw text.
    if let Ok(pretty) = serde_json::to_string_pretty(&rows) {
        seg.copy_text = pretty;
    }
    seg.assertions = rows;
    Ok(())
}

/// A row an assertion run can evaluate without the workspace: a valid JSONPath, a
/// `matches` pattern within the regex size cap, and no schema or OpenAPI file.
fn row_valid(row: &Assertion) -> bool {
    let target_valid = match &row.target {
        AssertTarget::JsonPath { path } => JsonPath::parse(path).is_ok(),
        AssertTarget::Schema { .. } | AssertTarget::OpenApi { .. } => false,
        AssertTarget::Status | AssertTarget::Header { .. } | AssertTarget::ResponseTime => true,
    };
    target_valid
        && (row.op != AssertOp::Matches
            || RegexBuilder::new(&row.expected)
                .size_limit(REGEX_SIZE_LIMIT)
                .build()
                .is_ok())
}

fn check_test(seg: &mut AiArtifact) -> Result<(), String> {
    if seg.raw.len() > sendrook_script::CHECK_LIMIT {
        return Err("too_large".to_owned());
    }
    sendrook_script::check(&seg.raw).map_err(|_| "syntax".to_owned())?;
    seg.script = Some(seg.raw.clone());
    Ok(())
}

fn invalid(kind: AiArtifactKind, reason: String) -> Diagnostic {
    let kind = match kind {
        AiArtifactKind::Request => "request",
        AiArtifactKind::Assertions => "assertions",
        AiArtifactKind::Test => "test",
    };
    let error = EngineError::AiInvalidOutput {
        kind: kind.to_owned(),
        reason,
    };
    Diagnostic {
        code: error.code().to_owned(),
        args: error.args(),
        message: error.to_string(),
    }
}

#[cfg(test)]
mod tests;
