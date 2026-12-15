use std::collections::BTreeMap;

use sendrook_model::{Diagnostic, ThemeDef};

use super::{normalized_json, parse_theme};
use crate::themes::{THEME_COLOR_KEYS, THEME_FILE_LIMIT};

/// Frost: light and dark, author `Ada`, fonts on light.
const F1: &str = r##"{"schema":"sendrook.theme/1","name":"Frost","author":"Ada","light":{"colors":{"bg":"#F8FAFC","fg":"#0f172a","accent":"#0369a1","bg-sidebar":"#e2e8f0"},"fonts":{"ui":["Inter","Helvetica Neue"],"mono":["JetBrains Mono"]}},"dark":{"colors":{"bg":"#0f172a","fg":"#e2e8f0","accent":"#38bdf8"}}}"##;
/// Midnight: dark only.
const F2: &str = r##"{"schema":"sendrook.theme/1","name":"Midnight","dark":{"colors":{"bg":"#101010","fg":"#f0f0f0"}}}"##;
/// Frost with invalid and low-contrast light colours and invalid fonts.
const F3: &str = r##"{"schema":"sendrook.theme/1","name":"Frost","author":"Ada","light":{"colors":{"bg":"#888888","fg":"#777777","accent":"var(--x)","bg-2":"url(https://e.test/a.png)","bg-3":"red;}","sep":"expression(1)","row-tree":"#000","fg-2":"rgb(10, 20, 30)","fg-3":"rgba(10,20,30,0.5)"},"fonts":{"ui":["Inter;x"],"mono":["A","B","C","D","E"]}},"dark":{"colors":{"bg":"#0f172a","fg":"#e2e8f0","accent":"#38bdf8"}}}"##;
/// Not JSON.
const F4: &str = r#"{"schema":"#;
/// Unsupported schema.
const F5: &str = r#"{"schema":"sendrook.theme/2","name":"X","dark":{}}"#;
/// No name.
const F6: &str = r#"{"schema":"sendrook.theme/1","dark":{"colors":{}}}"#;
/// No variant.
const F7: &str = r#"{"schema":"sendrook.theme/1","name":"X"}"#;

/// F1 padded with trailing spaces to `len` bytes.
fn padded_f1(len: usize) -> String {
    let mut text = F1.to_owned();
    text.push_str(&" ".repeat(len - F1.len()));
    text
}

fn parse_ok(text: &str) -> (ThemeDef, Vec<Diagnostic>) {
    parse_theme(text.as_bytes()).expect("theme parses")
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn assert_err(text: &str, code: &str, expected: &[(&str, &str)]) {
    let err = parse_theme(text.as_bytes()).expect_err("theme is rejected");
    assert_eq!(err.code(), code, "{err}");
    assert_eq!(err.args(), args(expected), "{err}");
}

fn with_code<'a>(diags: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    diags.iter().filter(|d| d.code == code).collect()
}

#[test]
fn ac02_a_frost_parses_lowercased_with_fonts_in_order() {
    let (def, diags) = parse_ok(F1);
    assert_eq!(def.name, "Frost");
    assert_eq!(def.author.as_deref(), Some("Ada"));
    let light = def.light.as_ref().expect("light variant");
    assert_eq!(light.colors["bg"], "#f8fafc");
    assert_eq!(light.colors["fg"], "#0f172a");
    assert_eq!(light.fonts.ui, ["Inter", "Helvetica Neue"]);
    assert_eq!(light.fonts.mono, ["JetBrains Mono"]);
    let dark = def.dark.as_ref().expect("dark variant");
    assert_eq!(dark.colors["accent"], "#38bdf8");
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn ac02_b_normalized_json_round_trips_in_fixed_key_order() {
    let (def, _) = parse_ok(F1);
    let text = normalized_json(&def);
    assert!(text.ends_with('\n'), "{text}");
    assert!(!text.contains('\r'), "{text}");

    let (again, diags) = parse_ok(&text);
    assert_eq!(again, def);
    assert!(diags.is_empty(), "{diags:?}");

    let at = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("{needle} missing in {text}"))
    };
    let top = [
        "\n  \"schema\"",
        "\n  \"name\"",
        "\n  \"author\"",
        "\n  \"light\"",
        "\n  \"dark\"",
    ]
    .map(at);
    assert!(top.windows(2).all(|w| w[0] < w[1]), "{text}");

    // F1 lists light colours unsorted (bg, fg, accent, bg-sidebar); the output sorts them.
    let light = at("\"light\"");
    let dark = at("\"dark\"");
    let section = &text[light..dark];
    let pos = |key: &str| {
        section
            .find(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("{key} missing in {section}"))
    };
    let colors = ["accent", "bg", "bg-sidebar", "fg"].map(pos);
    assert!(colors.windows(2).all(|w| w[0] < w[1]), "{section}");
}

#[test]
fn ac02_c_dark_only_theme_has_no_light() {
    let (def, diags) = parse_ok(F2);
    assert_eq!(def.name, "Midnight");
    assert_eq!(def.author, None);
    assert_eq!(def.light, None);
    assert!(def.dark.is_some());
    assert!(diags.is_empty(), "{diags:?}");
}

#[test]
fn ac03_a_syntax_error_reports_serde_line_and_column() {
    assert_err(F4, "color_theme.syntax", &[("line", "1"), ("column", "10")]);
}

#[test]
fn ac03_b_schema_name_and_variant_are_required() {
    assert_err(
        F5,
        "color_theme.schema_unsupported",
        &[("schema", "sendrook.theme/2")],
    );
    assert_err(F6, "color_theme.name_missing", &[]);
    assert_err(F7, "color_theme.no_variant", &[]);
}

#[test]
fn ac03_c_size_limit_is_inclusive() {
    assert_eq!(THEME_FILE_LIMIT, 65_536);
    assert_err(
        &padded_f1(65_537),
        "color_theme.too_large",
        &[("bytes", "65537"), ("max", "65536")],
    );
    let (def, _) = parse_ok(&padded_f1(65_536));
    assert_eq!(def.name, "Frost");
}

#[test]
fn ac04_a_invalid_colors_are_dropped_with_verbatim_value() {
    let (def, diags) = parse_ok(F3);
    let light = def.light.as_ref().expect("light variant");
    for key in ["accent", "bg-2", "bg-3", "sep", "row-tree"] {
        assert!(!light.colors.contains_key(key), "{key} kept: {light:?}");
    }
    let invalid = with_code(&diags, "color_theme.invalid_color");
    let expected = [
        ("accent", "var(--x)"),
        ("bg-2", "url(https://e.test/a.png)"),
        ("bg-3", "red;}"),
        ("sep", "expression(1)"),
    ];
    assert_eq!(invalid.len(), expected.len(), "{diags:?}");
    for (key, value) in expected {
        let want = args(&[("variant", "light"), ("key", key), ("value", value)]);
        assert!(
            invalid.iter().any(|d| d.args == want),
            "no invalid_color for {key}: {diags:?}"
        );
    }
}

#[test]
fn ac04_b_unknown_keys_and_invalid_fonts_are_dropped() {
    let (def, diags) = parse_ok(F3);
    let unknown = with_code(&diags, "color_theme.unknown_key");
    assert_eq!(unknown.len(), 1, "{diags:?}");
    assert_eq!(
        unknown[0].args,
        args(&[("variant", "light"), ("key", "row-tree")])
    );

    let fonts = with_code(&diags, "color_theme.invalid_font");
    assert_eq!(fonts.len(), 2, "{diags:?}");
    for key in ["ui", "mono"] {
        let want = args(&[("variant", "light"), ("key", key)]);
        assert!(
            fonts.iter().any(|d| d.args == want),
            "no invalid_font for {key}: {diags:?}"
        );
    }
    let light = def.light.as_ref().expect("light variant");
    assert!(light.fonts.ui.is_empty(), "{light:?}");
    assert!(light.fonts.mono.is_empty(), "{light:?}");
}

#[test]
fn ac04_c_low_contrast_warns_and_valid_rgb_values_are_kept() {
    let (def, diags) = parse_ok(F3);
    let low = with_code(&diags, "color_theme.low_contrast");
    assert_eq!(low.len(), 1, "{diags:?}");
    assert_eq!(
        low[0].args,
        args(&[("variant", "light"), ("pair", "fg/bg"), ("ratio", "1.3")])
    );
    assert_eq!(diags.len(), 8, "{diags:?}");

    let light = def.light.as_ref().expect("light variant");
    assert_eq!(light.colors["bg"], "#888888");
    assert_eq!(light.colors["fg"], "#777777");
    assert_eq!(light.colors["fg-2"], "rgb(10, 20, 30)");
    assert_eq!(light.colors["fg-3"], "rgba(10,20,30,0.5)");
}

/// Body of the first rule block whose selector line is exactly `selector {`.
fn css_block<'a>(css: &'a str, selector: &str) -> &'a str {
    let open = format!("\n{selector} {{\n");
    let start = css
        .find(&open)
        .unwrap_or_else(|| panic!("no `{selector}` block"))
        + open.len();
    let len = css[start..]
        .find("\n}")
        .unwrap_or_else(|| panic!("`{selector}` block not closed"));
    &css[start..start + len]
}

fn declares(block: &str, key: &str) -> bool {
    let prop = format!("--{key}:");
    block
        .lines()
        .any(|line| line.trim_start().starts_with(&prop))
}

#[test]
fn theme_color_keys_exist_in_tokens_css() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../app/ui/src/lib/styles/tokens.css"
    );
    let css = std::fs::read_to_string(path).expect("tokens.css readable");
    let light = css_block(&css, ":root");
    let dark = css_block(&css, ":root[data-theme='dark']");
    assert_eq!(THEME_COLOR_KEYS.len(), 30);
    for key in THEME_COLOR_KEYS {
        assert!(declares(light, key), "--{key} missing in :root");
        assert!(declares(dark, key), "--{key} missing in dark block");
    }
}
