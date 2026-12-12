//! Loading run data files (CSV and JSON) into rows of variables.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sendrook_engine::{EngineError, load_run_data};
use sendrook_model::{RunData, Variables};
use tempfile::TempDir;

/// Writes `bytes` to `name` inside a fresh temp dir; keep the dir alive while using the path.
fn write(name: &str, bytes: &[u8]) -> (TempDir, PathBuf) {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (dir, path)
}

fn load_ok(name: &str, bytes: &[u8]) -> RunData {
    let (_dir, path) = write(name, bytes);
    match load_run_data(&path) {
        Ok(data) => data,
        Err(e) => panic!("load failed: {} {:?}", e.code(), e.args()),
    }
}

/// Loads a file expected to fail; returns the error code, args and the file path.
fn load_err(name: &str, bytes: &[u8]) -> (String, BTreeMap<String, String>, String) {
    let (_dir, path) = write(name, bytes);
    let err: EngineError = load_run_data(&path).expect_err("load must fail");
    (
        err.code().to_string(),
        err.args(),
        path.display().to_string(),
    )
}

fn row(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn csv_rows_use_header_names_and_keep_quoted_commas_with_crlf() {
    let data = load_ok(
        "customers.csv",
        b"customer,tier\r\nacme,\"gold, plus\"\r\nglobex,silver\r\n",
    );
    assert_eq!(data.name, "customers.csv");
    assert_eq!(
        data.rows,
        vec![
            row(&[("customer", "acme"), ("tier", "gold, plus")]),
            row(&[("customer", "globex"), ("tier", "silver")]),
        ]
    );
}

#[test]
fn csv_lf_line_endings_read_the_same() {
    let data = load_ok("lf.csv", b"customer,tier\nacme,gold\n");
    assert_eq!(
        data.rows,
        vec![row(&[("customer", "acme"), ("tier", "gold")])]
    );
}

#[test]
fn csv_leading_bom_is_dropped_from_first_header() {
    let data = load_ok(
        "customers-bom.csv",
        b"\xEF\xBB\xBFcustomer,tier\nacme,gold\n",
    );
    let first_key = data.rows[0].keys().next().cloned();
    assert_eq!(first_key.as_deref(), Some("customer"));
    assert_eq!(
        data.rows[0].get("customer").map(String::as_str),
        Some("acme")
    );
}

#[test]
fn csv_doubled_quotes_unescape_and_quoted_newlines_stay() {
    let data = load_ok("quotes.csv", b"a,b\n\"a \"\"b\"\"\",\"line1\nline2\"\n");
    assert_eq!(
        data.rows,
        vec![row(&[("a", "a \"b\""), ("b", "line1\nline2")])]
    );
}

#[test]
fn csv_row_with_extra_field_reports_its_line() {
    let (code, args, path) = load_err(
        "ragged.csv",
        b"customer,tier\nacme,gold\nglobex,silver,extra\n",
    );
    assert_eq!(code, "run.data_invalid");
    assert_eq!(args.get("path"), Some(&path));
    assert_eq!(args.get("line").map(String::as_str), Some("3"));
    assert!(args.get("message").is_some_and(|m| !m.is_empty()));
}

#[test]
fn csv_empty_header_name_is_invalid_on_line_1() {
    let (code, args, path) = load_err("blank.csv", b"customer,,tier\nacme,x,gold\n");
    assert_eq!(code, "run.data_invalid");
    assert_eq!(args.get("path"), Some(&path));
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
}

#[test]
fn csv_duplicate_header_name_is_invalid_on_line_1() {
    let (code, args, _) = load_err("dup.csv", b"a,a\n1,2\n");
    assert_eq!(code, "run.data_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
}

#[test]
fn csv_header_only_has_no_rows() {
    let (code, args, path) = load_err("empty.csv", b"customer,tier\n");
    assert_eq!(code, "run.data_empty");
    assert_eq!(args.get("path"), Some(&path));
}

#[test]
fn csv_invalid_utf8_is_invalid() {
    let (code, args, path) = load_err("bad.csv", b"customer,tier\nac\xFFme,gold\n");
    assert_eq!(code, "run.data_invalid");
    assert_eq!(args.get("path"), Some(&path));
    assert_eq!(args.get("line").map(String::as_str), Some("2"));
}

#[test]
fn csv_uppercase_extension_reads_as_csv() {
    let data = load_ok("UPPER.CSV", b"a\n1\n");
    assert_eq!(data.name, "UPPER.CSV");
    assert_eq!(data.rows, vec![row(&[("a", "1")])]);
}

#[test]
fn other_extension_is_unsupported() {
    let (code, args, path) = load_err("data.TXT", b"a\n1\n");
    assert_eq!(code, "run.data_unsupported");
    assert_eq!(args.get("path"), Some(&path));
    assert_eq!(args.get("extension").map(String::as_str), Some("txt"));
}

#[test]
fn missing_file_is_an_io_error() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("missing.csv");
    let err = load_run_data(&path).expect_err("missing file must fail");
    assert_eq!(err.code(), "run.data_io");
    let args = err.args();
    assert_eq!(args.get("path"), Some(&path.display().to_string()));
    assert!(args.get("message").is_some_and(|m| !m.is_empty()));
}

#[test]
fn json_rows_keep_strings_and_compact_other_values() {
    let data = load_ok(
        "customers.json",
        br#"[
  {"customer": "acme", "tier": "gold, plus", "n": 1, "vip": true, "meta": null},
  {"customer": "globex", "tier": "silver", "n": 2.5, "vip": false, "meta": {"a": [1]}}
]"#,
    );
    assert_eq!(data.name, "customers.json");
    assert_eq!(
        data.rows,
        vec![
            row(&[
                ("customer", "acme"),
                ("tier", "gold, plus"),
                ("n", "1"),
                ("vip", "true"),
                ("meta", "null"),
            ]),
            row(&[
                ("customer", "globex"),
                ("tier", "silver"),
                ("n", "2.5"),
                ("vip", "false"),
                ("meta", r#"{"a":[1]}"#),
            ]),
        ]
    );
}

#[test]
fn json_root_object_is_invalid_on_line_1() {
    let (code, args, path) = load_err("obj.json", br#"{"customer": "acme"}"#);
    assert_eq!(code, "run.data_invalid");
    assert_eq!(args.get("path"), Some(&path));
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
}

#[test]
fn json_non_object_element_names_its_index() {
    let (code, args, _) = load_err("mixed.json", br#"[{"customer": "acme"}, 5]"#);
    assert_eq!(code, "run.data_invalid");
    let message = args.get("message").cloned().unwrap_or_default();
    assert!(message.contains("element 1"), "message: {message}");
}

#[test]
fn json_syntax_error_reports_line_and_column() {
    let (code, args, path) = load_err("broken.json", b"[\n   {x}]");
    assert_eq!(code, "run.data_invalid");
    assert_eq!(args.get("path"), Some(&path));
    assert_eq!(args.get("line").map(String::as_str), Some("2"));
    assert_eq!(args.get("column").map(String::as_str), Some("5"));
}

#[test]
fn json_syntax_error_sentence_and_display_show_line_and_column() {
    let (_dir, path) = write("broken.json", b"[\n   {x}]");
    let err = load_run_data(&path).expect_err("load must fail");
    let shown = path.display().to_string();
    let en = sendrook_i18n::Translator::new("en").error(err.code(), &err.args());
    assert!(
        en.starts_with(&format!("{shown} line 2, column 5: ")),
        "{en}"
    );
    assert!(!en.contains("at line"), "{en}");
    let vi = sendrook_i18n::Translator::new("vi").error(err.code(), &err.args());
    assert!(vi.starts_with(&format!("{shown} dòng 2, cột 5: ")), "{vi}");
    assert!(
        err.to_string().starts_with(&format!("{shown}:2:5: ")),
        "{err}"
    );
}

#[test]
fn csv_error_sentence_and_display_have_no_column() {
    let (_dir, path) = write("extra.csv", b"a,b\n1,2\n1,2,3\n");
    let err = load_run_data(&path).expect_err("load must fail");
    let shown = path.display().to_string();
    for (lang, line) in [("en", "line 3: "), ("vi", "dòng 3: ")] {
        let text = sendrook_i18n::Translator::new(lang).error(err.code(), &err.args());
        assert!(text.starts_with(&format!("{shown} {line}")), "{text}");
        assert!(!text.contains('{'), "{text}");
    }
    assert!(
        err.to_string().starts_with(&format!("{shown}:3: ")),
        "{err}"
    );
}

#[test]
fn json_empty_array_has_no_rows() {
    let (code, args, path) = load_err("empty.json", b"[]");
    assert_eq!(code, "run.data_empty");
    assert_eq!(args.get("path"), Some(&path));
}

#[test]
fn json_uppercase_extension_reads_as_json() {
    let data = load_ok("DATA.JSON", br#"[{"a": "1"}]"#);
    assert_eq!(data.name, "DATA.JSON");
    assert_eq!(data.rows, vec![row(&[("a", "1")])]);
}
