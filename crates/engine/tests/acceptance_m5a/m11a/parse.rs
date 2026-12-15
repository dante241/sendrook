//! Theme files through `sendrook_engine::themes::{parse_theme, normalized_json,
//! THEME_COLOR_KEYS}`: the parsed `ThemeDef` of F1/F2, the normalized JSON form, the
//! refused files F4-F8, the dropped entries and warnings of F3, and the colour keys
//! declared in `tokens.css`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-02.a–c | `ac02_*` |
//! | AC-03.a–c | `ac03_*` |
//! | AC-04.a–c | `ac04_a_*`, `ac04_b_*`, `ac04_c_*` |
//! | AC-04.d | `ac04_d_theme_color_keys_exist_in_tokens_css` |

use std::fs;
use std::path::PathBuf;

use sendrook_engine::themes::{THEME_COLOR_KEYS, normalized_json, parse_theme};
use sendrook_model::{Diagnostic, ThemeDef};

use super::support::*;

fn parsed(bytes: &str) -> (ThemeDef, Vec<Diagnostic>) {
    parse_theme(bytes.as_bytes()).unwrap_or_else(|e| panic!("parse: {} {:?}", e.code(), e.args()))
}

fn refused(bytes: &str) -> (String, std::collections::BTreeMap<String, String>) {
    fail(parse_theme(bytes.as_bytes()))
}

#[test]
fn ac02_a_frost_parses_with_lowercase_hex_and_fonts_in_order() {
    let (def, diags) = parsed(F1);
    assert_eq!(def.name, "Frost");
    assert_eq!(def.author.as_deref(), Some("Ada"));
    let light = def.light.as_ref().expect("light");
    assert_eq!(light.colors["bg"], "#f8fafc");
    assert_eq!(light.colors["fg"], "#0f172a");
    assert_eq!(light.fonts.ui, vec!["Inter", "Helvetica Neue"]);
    assert_eq!(light.fonts.mono, vec!["JetBrains Mono"]);
    let dark = def.dark.as_ref().expect("dark");
    assert_eq!(dark.colors["accent"], "#38bdf8");
    assert!(diags.is_empty(), "{:?}", coded(&diags));
}

#[test]
fn ac02_b_normalized_json_parses_back_with_ordered_keys() {
    let (def, _) = parsed(F1);
    let text = normalized_json(&def);
    let (back, diags) = parsed(&text);
    assert_eq!(back, def);
    assert!(diags.is_empty(), "{:?}", coded(&diags));
    assert!(text.ends_with('\n'), "{text:?}");
    assert!(!text.contains('\r'), "LF only: {text:?}");
    let top: Vec<usize> = ["schema", "name", "author", "light", "dark"]
        .iter()
        .map(|k| {
            text.find(&format!("\n  \"{k}\":"))
                .unwrap_or_else(|| panic!("no top-level {k} in {text}"))
        })
        .collect();
    assert!(
        top.windows(2).all(|w| w[0] < w[1]),
        "top-level order: {text}"
    );
    let light = &text[top[3]..top[4]];
    let colors: Vec<usize> = ["accent", "bg", "bg-sidebar", "fg"]
        .iter()
        .map(|k| {
            light
                .find(&format!("\"{k}\":"))
                .unwrap_or_else(|| panic!("no colour {k} in {light}"))
        })
        .collect();
    assert!(
        colors.windows(2).all(|w| w[0] < w[1]),
        "colours sorted: {light}"
    );
}

#[test]
fn ac02_c_dark_only_theme_has_no_light() {
    let (def, diags) = parsed(F2);
    assert_eq!(def.name, "Midnight");
    assert_eq!(def.author, None);
    assert!(def.light.is_none());
    assert!(def.dark.is_some());
    assert!(diags.is_empty(), "{:?}", coded(&diags));
}

#[test]
fn ac03_a_syntax_error_has_line_and_column() {
    assert_eq!(
        refused(F4),
        (
            "color_theme.syntax".to_owned(),
            args(&[("line", "1"), ("column", "10")])
        )
    );
}

#[test]
fn ac03_b_schema_name_and_variant_are_required() {
    assert_eq!(
        refused(F5),
        (
            "color_theme.schema_unsupported".to_owned(),
            args(&[("schema", "sendrook.theme/2")])
        )
    );
    assert_eq!(refused(F6).0, "color_theme.name_missing");
    assert_eq!(refused(F7).0, "color_theme.no_variant");
}

#[test]
fn ac03_c_size_limit_is_65536_bytes() {
    let big = f8();
    assert_eq!(big.len(), 65_537);
    assert_eq!(
        refused(&big),
        (
            "color_theme.too_large".to_owned(),
            args(&[("bytes", "65537"), ("max", "65536")])
        )
    );
    let at_limit = padded_f1(65_536);
    assert_eq!(at_limit.len(), 65_536);
    let (def, _) = parsed(&at_limit);
    assert_eq!(def.name, "Frost");
}

#[test]
fn ac04_a_invalid_colours_are_dropped_with_a_warning_each() {
    let (def, diags) = parsed(F3);
    let light = def.light.as_ref().expect("light");
    for key in ["accent", "bg-2", "bg-3", "sep", "row-tree"] {
        assert!(
            !light.colors.contains_key(key),
            "{key} kept: {:?}",
            light.colors
        );
    }
    for (key, value) in [
        ("accent", "var(--x)"),
        ("bg-2", "url(https://e.test/a.png)"),
        ("bg-3", "red;}"),
        ("sep", "expression(1)"),
    ] {
        assert!(
            has(
                &diags,
                "color_theme.invalid_color",
                &[("variant", "light"), ("key", key), ("value", value)]
            ),
            "no invalid_color for {key}: {:?}",
            coded(&diags)
        );
    }
}

#[test]
fn ac04_b_unknown_keys_and_invalid_fonts_warn() {
    let (def, diags) = parsed(F3);
    assert!(
        has(
            &diags,
            "color_theme.unknown_key",
            &[("variant", "light"), ("key", "row-tree")]
        ),
        "{:?}",
        coded(&diags)
    );
    for key in ["ui", "mono"] {
        assert!(
            has(
                &diags,
                "color_theme.invalid_font",
                &[("variant", "light"), ("key", key)]
            ),
            "no invalid_font for {key}: {:?}",
            coded(&diags)
        );
    }
    assert!(def.light.as_ref().unwrap().fonts.ui.is_empty(), "ui kept");
}

#[test]
fn ac04_c_low_contrast_warns_once_and_valid_rgb_values_are_kept() {
    let (def, diags) = parsed(F3);
    let low: Vec<_> = diags
        .iter()
        .filter(|d| d.code == "color_theme.low_contrast")
        .collect();
    assert_eq!(low.len(), 1, "{:?}", coded(&diags));
    assert_eq!(
        low[0].args,
        args(&[("variant", "light"), ("pair", "fg/bg"), ("ratio", "1.3")])
    );
    let light = def.light.as_ref().unwrap();
    assert_eq!(light.colors["bg"], "#888888");
    assert_eq!(light.colors["fg"], "#777777");
    assert_eq!(light.colors["fg-2"], "rgb(10, 20, 30)");
    assert_eq!(light.colors["fg-3"], "rgba(10,20,30,0.5)");
}

/// The lines of the block that opens with the line `head` in `css`, up to its closing
/// `}` at column zero.
fn block<'a>(css: &'a str, head: &str) -> Vec<&'a str> {
    let mut lines = css.lines().skip_while(|l| l.trim_end() != head);
    assert!(lines.next().is_some(), "no `{head}` block");
    lines.take_while(|l| !l.starts_with('}')).collect()
}

#[test]
fn ac04_d_theme_color_keys_exist_in_tokens_css() {
    assert_eq!(
        THEME_COLOR_KEYS,
        [
            "bg",
            "bg-2",
            "bg-3",
            "bg-sheet",
            "bg-elev",
            "bg-sidebar",
            "bg-toolbar",
            "bg-menu",
            "card",
            "fg",
            "fg-2",
            "fg-3",
            "fg-ph",
            "sep",
            "accent",
            "link",
            "ok",
            "warn",
            "err",
            "m-get",
            "m-post",
            "m-put",
            "m-patch",
            "m-del",
            "m-other",
            "c-key",
            "c-str",
            "c-num",
            "c-kw",
            "c-dim",
        ]
    );
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../app/ui/src/lib/styles/tokens.css");
    let css = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    for head in [":root {", ":root[data-theme='dark'] {"] {
        let body = block(&css, head);
        for key in THEME_COLOR_KEYS {
            assert!(
                body.iter()
                    .any(|l| l.trim_start().starts_with(&format!("--{key}:"))),
                "`{head}` lacks --{key}"
            );
        }
    }
}
