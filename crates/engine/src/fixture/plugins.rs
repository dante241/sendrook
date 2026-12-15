//! Fixture plugins: the `.wat` modules of `crates/plugin/tests/fixtures/`, compiled
//! after their `__KEY__` placeholders are filled.

/// Text of every fixture by name.
const FIXTURES: &[(&str, &str)] = &[
    (
        "auth_const",
        include_str!("../../../plugin/tests/fixtures/auth_const.wat"),
    ),
    (
        "auth_http",
        include_str!("../../../plugin/tests/fixtures/auth_http.wat"),
    ),
    (
        "auth_vars",
        include_str!("../../../plugin/tests/fixtures/auth_vars.wat"),
    ),
    (
        "fn_const",
        include_str!("../../../plugin/tests/fixtures/fn_const.wat"),
    ),
    (
        "import_const",
        include_str!("../../../plugin/tests/fixtures/import_const.wat"),
    ),
    (
        "theme_only",
        include_str!("../../../plugin/tests/fixtures/theme_only.wat"),
    ),
    (
        "loop",
        include_str!("../../../plugin/tests/fixtures/loop.wat"),
    ),
    (
        "grow",
        include_str!("../../../plugin/tests/fixtures/grow.wat"),
    ),
    (
        "wasi",
        include_str!("../../../plugin/tests/fixtures/wasi.wat"),
    ),
    (
        "bad_ptr",
        include_str!("../../../plugin/tests/fixtures/bad_ptr.wat"),
    ),
    (
        "bad_json",
        include_str!("../../../plugin/tests/fixtures/bad_json.wat"),
    ),
    (
        "fail",
        include_str!("../../../plugin/tests/fixtures/fail.wat"),
    ),
    (
        "trap",
        include_str!("../../../plugin/tests/fixtures/trap.wat"),
    ),
    (
        "no_export",
        include_str!("../../../plugin/tests/fixtures/no_export.wat"),
    ),
];

/// Placeholder defaults; `__URL__` has none and must be passed.
const DEFAULTS: &[(&str, &str)] = &[
    ("__HOSTS__", r#"["127.0.0.1"]"#),
    ("__COUNT__", "1"),
    ("__SET_KEY__", "demo.token"),
    ("__SET_VALUE__", "t-1"),
    ("__GET_KEY__", "api_secret"),
    ("__PAGES__", "1"),
    (
        "__PARSE__",
        r#"{"collections":[{"id":"01JA0000000000000000000001","name":"Thunder","items":[{"type":"request","id":"01JA0000000000000000000002","name":"Ping","method":"GET","url":"https://example.test/ping"}]}],"environments":[],"warnings":[]}"#,
    ),
];

/// The module bytes of fixture `name` with `vars` (`("__KEY__", value)`) and then
/// the defaults filled in. Panics on an unknown fixture, a placeholder left over
/// or text that does not compile.
pub fn plugin_wasm(name: &str, vars: &[(&str, &str)]) -> Vec<u8> {
    let (_, source) = FIXTURES
        .iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no plugin fixture {name}"));
    let mut text = (*source).to_owned();
    // Every placeholder sits inside a WAT string or is a number: escape as string content.
    for (key, value) in vars.iter().chain(DEFAULTS) {
        text = text.replace(key, &value.replace('\\', r"\\").replace('"', r#"\""#));
    }
    if let Some(placeholder) = leftover(&text) {
        panic!("plugin fixture {name}: no value for {placeholder}");
    }
    wat::parse_str(&text).unwrap_or_else(|e| panic!("plugin fixture {name}: {e}"))
}

/// The first `__NAME__` placeholder left in `text`.
fn leftover(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(start) = rest.find("__") {
        let after = &rest[start + 2..];
        let len = after
            .find(|c: char| !(c.is_ascii_uppercase() || c == '_'))
            .unwrap_or(after.len());
        if after[..len]
            .strip_suffix("__")
            .is_some_and(|n| !n.is_empty())
        {
            return Some(&rest[start..start + 2 + len]);
        }
        rest = after;
    }
    None
}
