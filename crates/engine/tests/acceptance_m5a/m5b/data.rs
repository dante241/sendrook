//! Data files: CSV (AC-04.a–h) and JSON (AC-05.a–f).

use std::collections::BTreeMap;

use sendrook_engine::{EngineError, load_run_data};
use sendrook_model::RunData;

use super::support::*;

fn load(name: &str, bytes: &[u8]) -> Result<RunData, EngineError> {
    let dir = tempfile::tempdir().unwrap();
    load_run_data(&data_file(dir.path(), name, bytes))
}

/// Code and args of a failed load of `name`; `path` is checked against the file written.
fn fail(name: &str, bytes: &[u8]) -> (String, BTreeMap<String, String>) {
    let dir = tempfile::tempdir().unwrap();
    let path = data_file(dir.path(), name, bytes);
    let e = err_of(load_run_data(&path));
    let args = e.args();
    assert_eq!(
        args.get("path").map(String::as_str),
        Some(path.to_string_lossy().as_ref()),
        "{args:?}"
    );
    (e.code().to_string(), args)
}

fn arg<'a>(args: &'a BTreeMap<String, String>, key: &str) -> Option<&'a str> {
    args.get(key).map(String::as_str)
}

#[test]
fn ac04_a_csv_rows_with_quoted_commas_and_crlf() {
    let data = load("customers.csv", CUSTOMERS_CSV).unwrap();
    assert_eq!(data.name, "customers.csv");
    assert_eq!(
        data.rows,
        [
            row(&[("customer", "acme"), ("tier", "gold, plus")]),
            row(&[("customer", "globex"), ("tier", "silver")]),
        ]
    );
}

#[test]
fn ac04_b_bom_is_dropped() {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(CUSTOMERS_CSV);
    let data = load("customers-bom.csv", &bytes).unwrap();
    assert_eq!(
        data.rows[0].keys().next().map(String::as_str),
        Some("customer")
    );
}

#[test]
fn ac04_c_quotes_and_newlines_in_fields() {
    let data = load("q.csv", b"a,b\n\"a \"\"b\"\"\",\"x\ny\"\n").unwrap();
    assert_eq!(data.rows, [row(&[("a", "a \"b\""), ("b", "x\ny")])]);
}

#[test]
fn ac04_d_row_with_extra_field_names_its_line() {
    let (code, args) = fail(
        "bad.csv",
        b"customer,tier\nacme,gold\nglobex,silver,extra\n",
    );
    assert_eq!(code, "run.data_invalid");
    assert_eq!(arg(&args, "line"), Some("3"));
}

#[test]
fn ac04_e_empty_or_duplicate_header_is_line_one() {
    for bytes in [&b"customer,,tier\nx,y,z\n"[..], &b"a,a\n1,2\n"[..]] {
        let (code, args) = fail("h.csv", bytes);
        assert_eq!(code, "run.data_invalid");
        assert_eq!(arg(&args, "line"), Some("1"));
    }
}

#[test]
fn ac04_f_header_only_is_empty() {
    let (code, _) = fail("head.csv", b"customer,tier\r\n");
    assert_eq!(code, "run.data_empty");
}

#[test]
fn ac04_g_unsupported_extension_and_missing_file() {
    let (code, args) = fail("data.txt", b"a\n1\n");
    assert_eq!(code, "run.data_unsupported");
    assert_eq!(arg(&args, "extension"), Some("txt"));

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nope.csv");
    let e = err_of(load_run_data(&path));
    assert_eq!(e.code(), "run.data_io");
    let args = e.args();
    assert_eq!(arg(&args, "path"), Some(path.to_string_lossy().as_ref()));
    assert!(
        args.get("message").is_some_and(|m| !m.is_empty()),
        "{args:?}"
    );
}

#[test]
fn ac04_h_invalid_utf8_is_invalid() {
    let (code, _) = fail("bin.csv", b"a,b\n1,\xFF\n");
    assert_eq!(code, "run.data_invalid");
}

#[test]
fn ac05_a_json_rows_keep_strings() {
    let data = load("customers.json", CUSTOMERS_JSON.as_bytes()).unwrap();
    assert_eq!(data.name, "customers.json");
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0]["customer"], "acme");
    assert_eq!(data.rows[0]["tier"], "gold, plus");
}

#[test]
fn ac05_b_other_values_become_compact_json() {
    let data = load("customers.json", CUSTOMERS_JSON.as_bytes()).unwrap();
    let (a, b) = (&data.rows[0], &data.rows[1]);
    assert_eq!(
        (a["n"].as_str(), a["vip"].as_str(), a["meta"].as_str()),
        ("1", "true", "null")
    );
    assert_eq!((b["n"].as_str(), b["vip"].as_str()), ("2.5", "false"));
    assert_eq!(b["meta"], r#"{"a":[1]}"#);
}

#[test]
fn ac05_c_object_root_is_line_one() {
    let (code, args) = fail("o.json", br#"{"a":"1"}"#);
    assert_eq!(code, "run.data_invalid");
    assert_eq!(arg(&args, "line"), Some("1"));
}

#[test]
fn ac05_d_non_object_element_names_its_index() {
    let (code, args) = fail("e.json", br#"[{"a":"1"}, 2]"#);
    assert_eq!(code, "run.data_invalid");
    assert!(
        arg(&args, "message").is_some_and(|m| m.contains("element 1")),
        "{args:?}"
    );
}

#[test]
fn ac05_e_syntax_error_has_line_and_column() {
    let (code, args) = fail("s.json", b"[\n{\"a\"1}]");
    assert_eq!(code, "run.data_invalid");
    assert_eq!(
        (arg(&args, "line"), arg(&args, "column")),
        (Some("2"), Some("5"))
    );
}

#[test]
fn ac05_f_empty_array_and_upper_case_extension() {
    let (code, _) = fail("none.json", b"[]");
    assert_eq!(code, "run.data_empty");
    let data = load("rows.JSON", br#"[{"a":"1"}]"#).unwrap();
    assert_eq!(data.rows, [row(&[("a", "1")])]);
    assert_eq!(data.name, "rows.JSON");
}
