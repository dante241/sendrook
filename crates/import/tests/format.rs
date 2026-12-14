//! Token-based pretty printers for JSON and XML bodies.

use sendrook_import::format;

#[path = "format/m7a.rs"]
mod m7a;
#[path = "format/m7b.rs"]
mod m7b;
#[path = "format/m8a.rs"]
mod m8a;

/// `text` without the whitespace that sits outside JSON strings.
fn compact_json(text: &str) -> String {
    let mut out = String::new();
    let (mut in_string, mut escaped) = (false, false);
    for c in text.chars() {
        if in_string {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_string = false;
            }
        } else if !c.is_whitespace() {
            in_string = c == '"';
            out.push(c);
        }
    }
    out
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches(' ').len()
}

#[test]
fn ac_07_b_json_indented_two_spaces_keeping_number_text_and_key_order() {
    let input = r#"{"n":12345678901234567890,"a":[1,2]}"#;
    let out = format::pretty_json(input).unwrap();
    assert!(out.contains("12345678901234567890"), "{out}");
    assert_eq!(compact_json(&out), input, "only whitespace changes: {out}");
    assert!(out.lines().count() > 1, "{out}");
    let n_line = out
        .lines()
        .find(|l| l.trim_start().starts_with(r#""n""#))
        .unwrap_or_else(|| panic!("no line for key n: {out}"));
    assert_eq!(indent(n_line), 2, "{out}");
    assert!(out.find(r#""n""#) < out.find(r#""a""#), "{out}");
}

#[test]
fn json_duplicate_keys_are_kept() {
    let input = r#"{"a":1,"a":2}"#;
    let out = format::pretty_json(input).unwrap();
    assert_eq!(compact_json(&out), input, "{out}");
    assert_eq!(out.matches(r#""a""#).count(), 2, "{out}");
}

#[test]
fn ac_07_c_xml_three_lines_indented_two_spaces() {
    let out = format::pretty_xml("<a><b>1</b></a>").unwrap();
    assert_eq!(
        out.lines().collect::<Vec<_>>(),
        ["<a>", "  <b>1</b>", "</a>"],
        "{out}"
    );
}

#[test]
fn ac_07_g_invalid_json_reports_line_and_column() {
    let err = format::pretty_json(r#"{"a":1,"#).unwrap_err();
    assert_eq!(err.code(), "format.json_invalid");
    let args = err.args();
    assert_eq!(args.get("line").map(String::as_str), Some("1"), "{args:?}");
    assert!(args.contains_key("column"), "{args:?}");
}

#[test]
fn invalid_xml_reports_line_and_column() {
    let err = format::pretty_xml("<a><b>1</a>").unwrap_err();
    assert_eq!(err.code(), "format.xml_invalid");
    let args = err.args();
    assert!(
        args.contains_key("line") && args.contains_key("column"),
        "{args:?}"
    );
}
