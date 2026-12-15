//! Mock server codes listed in `ERROR_CODES` (every code `EngineError::code` returns) /
//! `WARNING_CODES`, translated in `en` (exact sentence) and `vi` (different text, same
//! argument names) (AC-01.f); the problem-body code `mock.no_response` has an `en` +
//! `vi` message too. The spec names no `EngineError` variant, so `code()`/`args()` of
//! each one are pinned through its `ERROR_CODES` entry and the argument names of its
//! messages here, and through the engine calls that return it in their own tests.

use std::fs;
use std::path::Path;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

/// Contract codes (Hợp đồng chung › Mã): (code, is an error code, args, `en` sentence).
const CODES: &[(&str, bool, &[&str], &str)] = &[
    (
        "mock.port_in_use",
        true,
        &["port"],
        "Port { $port } is already in use",
    ),
    (
        "mock.bind_failed",
        true,
        &["port", "message"],
        "Cannot listen on 127.0.0.1:{ $port }: { $message }",
    ),
    (
        "mock.not_found",
        true,
        &["id"],
        "Mock server { $id } was not found",
    ),
    (
        "mock.already_running",
        true,
        &["id"],
        "Mock server { $id } is already running",
    ),
    (
        "mock.invalid_knobs",
        true,
        &["field"],
        "Invalid { $field }: latency is 0 to 60000 ms, error rate 0 to 100 %",
    ),
    (
        "mock.example_skipped",
        false,
        &["name", "reason"],
        "Example { $name } was skipped: { $reason -> [too_large] its body is over 16 MiB *[unreadable] its body file cannot be read }",
    ),
];

fn ftl(lang: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(path).unwrap()
}

/// The full text of message `key` in `ftl` (value after `=`, then its indented lines),
/// whitespace runs collapsed to one space so a multi-line select compares as one line.
fn message(ftl: &str, key: &str) -> Option<String> {
    let mut lines = ftl.lines().skip_while(|l| {
        l.starts_with(' ') || l.split_once('=').is_none_or(|(k, _)| k.trim() != key)
    });
    let (_, first) = lines.next()?.split_once('=')?;
    let rest = lines.take_while(|l| l.starts_with(' '));
    let text: Vec<&str> = [first]
        .into_iter()
        .chain(rest)
        .flat_map(str::split_whitespace)
        .collect();
    Some(text.join(" "))
}

#[test]
fn ac01_f_mock_codes_listed_and_translated_in_en_and_vi() {
    let (en, vi) = (ftl("en"), ftl("vi"));
    for (code, error, args, sentence) in CODES {
        // `ERROR_CODES` (biến thể `EngineError` mới) / `WARNING_CODES`
        let (list, other) = if *error {
            (ERROR_CODES, WARNING_CODES)
        } else {
            (WARNING_CODES, ERROR_CODES)
        };
        assert!(list.contains(code), "{code} not listed");
        assert!(!other.contains(code), "{code} listed in the wrong list");
        // key `errors.ftl` en + vi, `.` → `-`; en như dưới, vi khác en
        let key = code.replace('.', "-");
        let en_text = message(&en, &key).unwrap_or_else(|| panic!("en has no `{key}`"));
        assert_eq!(en_text, *sentence, "en `{key}`");
        let vi_text = message(&vi, &key).unwrap_or_else(|| panic!("vi has no `{key}`"));
        assert_ne!(vi_text, en_text, "vi `{key}` is not translated");
        for arg in args.iter().map(|a| format!("${a}")) {
            assert!(en_text.contains(&arg), "en {code} lacks {arg}");
            assert!(vi_text.contains(&arg), "vi {code} lacks {arg}");
        }
    }
}

#[test]
fn ac01_f_example_skipped_reason_is_a_fluent_selector_in_vi() {
    // `reason` là khoá chọn Fluent (`too_large` | `unreadable`); vi dịch cả hai nhánh.
    let vi = message(&ftl("vi"), "mock-example_skipped").expect("vi mock-example_skipped");
    let compact: String = vi.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("{$reason->"), "{vi}");
    assert!(compact.contains("[too_large]"), "{vi}");
    assert!(compact.contains("*[unreadable]"), "{vi}");
}

#[test]
fn ac01_f_no_response_problem_code_translated_in_en_and_vi() {
    // `mock.no_response` key `mock-no_response` en "No response of the operation matches
    // the request" + vi; không vào `ERROR_CODES`/`WARNING_CODES`.
    let en = message(&ftl("en"), "mock-no_response").expect("en has no `mock-no_response`");
    assert_eq!(en, "No response of the operation matches the request");
    let vi = message(&ftl("vi"), "mock-no_response").expect("vi has no `mock-no_response`");
    assert_ne!(vi, en, "vi `mock-no_response` is not translated");
    assert!(!ERROR_CODES.contains(&"mock.no_response"));
    assert!(!WARNING_CODES.contains(&"mock.no_response"));
}
