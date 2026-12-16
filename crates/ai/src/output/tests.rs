//! Unit tests of reply parsing and artifact checks.

use sendrook_model::{AiArtifact, AiArtifactKind, AiSegment, AssertOp, AssertTarget, Assertion};

use super::{check, parse};

/// Regex size limit of the assertion evaluator (`assertions::REGEX_SIZE_LIMIT`).
const REGEX_SIZE_LIMIT: usize = 1 << 20;

fn fence(lang: &str, body: &str) -> String {
    format!("```{lang}\n{body}\n```")
}

/// The single artifact of a reply holding one fence, after `check`.
fn checked(lang: &str, body: &str) -> AiArtifact {
    let mut segments = parse(&fence(lang, body));
    assert_eq!(segments.len(), 1, "one fence, one segment: {segments:?}");
    match segments.remove(0) {
        AiSegment::Artifact(mut artifact) => {
            check(&mut artifact);
            *artifact
        }
        other => panic!("expected an artifact, got {other:?}"),
    }
}

fn assert_invalid(artifact: &AiArtifact, kind: &str, reason: &str) {
    assert_eq!(artifact.problems.len(), 1, "{:?}", artifact.problems);
    let problem = &artifact.problems[0];
    assert_eq!(problem.code, "ai.invalid_output");
    assert_eq!(problem.args.get("kind").map(String::as_str), Some(kind));
    assert_eq!(problem.args.get("reason").map(String::as_str), Some(reason));
}

fn row(target: &str, op: &str, expected: &str) -> String {
    format!(r#"{{"target":{target},"op":"{op}","expected":{expected}}}"#)
}

fn rows(items: &[String]) -> String {
    format!("[{}]", items.join(","))
}

fn status_row() -> String {
    row(r#"{"kind":"status"}"#, "eq", r#""200""#)
}

#[test]
fn ac15_a_plain_text_is_one_text_segment() {
    assert_eq!(
        parse("hi"),
        vec![AiSegment::Text {
            text: "hi".to_owned()
        }]
    );
}

#[test]
fn ac15_a_json_fence_between_text_is_code() {
    let segments = parse(&format!("before\n{}\nafter", fence("json", "{}")));
    assert_eq!(segments.len(), 3, "{segments:?}");
    assert!(
        matches!(&segments[0], AiSegment::Text { text } if text.trim() == "before"),
        "{segments:?}"
    );
    assert_eq!(
        segments[1],
        AiSegment::Code {
            lang: "json".to_owned(),
            text: "{}".to_owned()
        }
    );
    assert!(
        matches!(&segments[2], AiSegment::Text { text } if text.trim() == "after"),
        "{segments:?}"
    );
}

#[test]
fn ac15_b_sendrook_fences_are_artifacts_in_order() {
    let reply = format!(
        "{}\n{}\n{}",
        fence("sendrook-request", "curl http://127.0.0.1:8080/uuid"),
        fence("sendrook-assertions", "[]"),
        fence("sendrook-test", "pm.test('ok', () => {});"),
    );
    let artifacts: Vec<(AiArtifactKind, String)> = parse(&reply)
        .into_iter()
        .filter_map(|segment| match segment {
            AiSegment::Artifact(artifact) => Some((artifact.kind, artifact.raw)),
            _ => None,
        })
        .collect();
    assert_eq!(
        artifacts,
        vec![
            (
                AiArtifactKind::Request,
                "curl http://127.0.0.1:8080/uuid".to_owned()
            ),
            (AiArtifactKind::Assertions, "[]".to_owned()),
            (AiArtifactKind::Test, "pm.test('ok', () => {});".to_owned()),
        ]
    );
}

#[test]
fn ac15_c_sixth_artifact_fence_becomes_code() {
    let reply = (0..6)
        .map(|i| fence("sendrook-test", &format!("pm.test('t{i}', () => {{}});")))
        .collect::<Vec<_>>()
        .join("\n");
    let fenced: Vec<AiSegment> = parse(&reply)
        .into_iter()
        .filter(|segment| !matches!(segment, AiSegment::Text { .. }))
        .collect();
    assert_eq!(fenced.len(), 6, "{fenced:?}");
    for (i, segment) in fenced[..5].iter().enumerate() {
        match segment {
            AiSegment::Artifact(artifact) => {
                assert_eq!(artifact.kind, AiArtifactKind::Test);
                assert_eq!(artifact.raw, format!("pm.test('t{i}', () => {{}});"));
            }
            other => panic!("segment {i}: expected an artifact, got {other:?}"),
        }
    }
    assert_eq!(
        fenced[5],
        AiSegment::Code {
            lang: "sendrook-test".to_owned(),
            text: "pm.test('t5', () => {});".to_owned()
        }
    );
}

#[test]
fn ac15_d_unclosed_fence_is_text_to_the_end() {
    let reply = "intro\n```json\n{\"a\": 1}\nmore";
    let segments = parse(reply);
    let mut joined = String::new();
    for segment in &segments {
        match segment {
            AiSegment::Text { text } => joined.push_str(text),
            other => panic!("expected only text, got {other:?}"),
        }
    }
    assert_eq!(joined, reply);
}

#[test]
fn ac15_d_empty_reply_has_no_segments() {
    assert_eq!(parse(""), Vec::<AiSegment>::new());
}

#[test]
fn ac16_a_curl_fence_becomes_get_request() {
    let curl = "curl -H 'Accept: application/json' http://127.0.0.1:8080/uuid";
    let artifact = checked("sendrook-request", curl);
    assert_eq!(artifact.problems, vec![]);
    assert_eq!(artifact.copy_text, curl);
    let request = artifact.request.expect("request parsed");
    assert_eq!(request.method, "GET");
    assert_eq!(request.url, "http://127.0.0.1:8080/uuid");
    assert!(
        request
            .headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case("accept") && h.value == "application/json"),
        "{:?}",
        request.headers
    );
}

#[test]
fn ac16_d_non_curl_fence_is_invalid_request() {
    let artifact = checked("sendrook-request", "echo hi");
    assert_invalid(&artifact, "request", "curl");
    assert_eq!(artifact.request, None);
}

#[test]
fn ac17_a_valid_rows_parse_and_copy_as_pretty_json() {
    let body = rows(&[
        status_row(),
        row(
            r#"{"kind":"header","name":"content-type"}"#,
            "contains",
            r#""json""#,
        ),
        row(
            r#"{"kind":"json_path","path":"$.json.name"}"#,
            "eq",
            r#""Sendrook""#,
        ),
    ]);
    let artifact = checked("sendrook-assertions", &body);
    assert_eq!(artifact.problems, vec![]);
    let expected: Vec<(AssertTarget, AssertOp, &str)> = vec![
        (AssertTarget::Status, AssertOp::Eq, "200"),
        (
            AssertTarget::Header {
                name: "content-type".to_owned(),
            },
            AssertOp::Contains,
            "json",
        ),
        (
            AssertTarget::JsonPath {
                path: "$.json.name".to_owned(),
            },
            AssertOp::Eq,
            "Sendrook",
        ),
    ];
    let got: Vec<(AssertTarget, AssertOp, &str)> = artifact
        .assertions
        .iter()
        .map(|a| (a.target.clone(), a.op.clone(), a.expected.as_str()))
        .collect();
    assert_eq!(got, expected);
    let pretty = serde_json::to_string_pretty::<Vec<Assertion>>(&artifact.assertions)
        .expect("serialize assertions");
    assert_eq!(artifact.copy_text, pretty);
}

#[test]
fn ac17_d_broken_json_is_reason_json() {
    let artifact = checked("sendrook-assertions", "[{\"target\":");
    assert_invalid(&artifact, "assertions", "json");
    assert_eq!(artifact.assertions, vec![]);
}

#[test]
fn ac17_d_fifty_one_rows_is_too_many() {
    let artifact = checked("sendrook-assertions", &rows(&vec![status_row(); 51]));
    assert_invalid(&artifact, "assertions", "too_many");
    assert_eq!(artifact.assertions, vec![]);
}

#[test]
fn ac17_d_bad_json_path_names_its_row() {
    let body = rows(&[row(r#"{"kind":"json_path","path":"$..["}"#, "eq", r#""x""#)]);
    let artifact = checked("sendrook-assertions", &body);
    assert_invalid(&artifact, "assertions", "row[0]");
    assert_eq!(artifact.assertions, vec![]);
}

// The limit mirrors `REGEX_SIZE_LIMIT = 1 << 20` in `crates/engine/src/assertions.rs:21`.
#[test]
fn ac17_d_regex_over_size_limit_names_its_row() {
    let pattern = "a".repeat(REGEX_SIZE_LIMIT + 1);
    let body = rows(&[
        status_row(),
        status_row(),
        row(
            r#"{"kind":"header","name":"content-type"}"#,
            "matches",
            &format!("\"{pattern}\""),
        ),
    ]);
    let artifact = checked("sendrook-assertions", &body);
    assert_invalid(&artifact, "assertions", "row[2]");
    assert_eq!(artifact.assertions, vec![]);
}

#[test]
fn ac17_d_schema_target_names_its_row() {
    let body = rows(&[
        status_row(),
        row(r#"{"kind":"schema","path":"schema.json"}"#, "eq", r#""""#),
    ]);
    let artifact = checked("sendrook-assertions", &body);
    assert_invalid(&artifact, "assertions", "row[1]");
    assert_eq!(artifact.assertions, vec![]);
}

#[test]
fn ac18_c_broken_test_script_is_reason_syntax() {
    let artifact = checked("sendrook-test", "pm.test(");
    assert_invalid(&artifact, "test", "syntax");
    assert_eq!(artifact.script, None);
}

#[test]
fn ac18_c_test_script_over_64_kib_is_too_large() {
    let code = format!("//{}", "a".repeat(65_537 - 2));
    assert_eq!(code.len(), 65_537);
    let artifact = checked("sendrook-test", &code);
    assert_invalid(&artifact, "test", "too_large");
    assert_eq!(artifact.script, None);
}

#[test]
fn ac18_d_valid_test_script_is_kept() {
    let code = "pm.test('ok', () => pm.expect(pm.response.code).to.eql(200));";
    let artifact = checked("sendrook-test", code);
    assert_eq!(artifact.problems, vec![]);
    assert_eq!(artifact.script.as_deref(), Some(code));
    assert_eq!(artifact.copy_text, code);
}
