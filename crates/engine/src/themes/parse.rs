//! Reading and checking theme files, and writing them back normalized.

use std::sync::LazyLock;

use regex::Regex;
use sendrook_model::{Diagnostic, THEME_SCHEMA, ThemeDef, ThemeFonts, ThemeVariant};
use serde_json::{Map, Value};

use super::{THEME_COLOR_KEYS, THEME_FILE_LIMIT};
use crate::EngineError;

/// Substrings that make a colour value invalid whatever else it holds.
const FORBIDDEN: &[&str] = &["var(", "url(", ";", "{", "}", "\\", "expression("];
/// Most font family names in one list.
const MAX_FONTS: usize = 4;
/// Colour pairs (text, background) checked for contrast.
const CONTRAST_PAIRS: &[(&str, &str)] = &[("fg", "bg"), ("fg", "bg-sidebar")];
/// Least WCAG contrast ratio of text on its background.
const MIN_CONTRAST: f64 = 4.5;

/// Pattern of one font family name (the literal pattern always compiles).
static FONT_NAME: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^[\p{L}\p{N} _.-]{1,64}$").ok());

/// The theme in `bytes` (a theme file) and the warnings of what was dropped from it.
pub fn parse_theme(bytes: &[u8]) -> Result<(ThemeDef, Vec<Diagnostic>), EngineError> {
    let size = bytes.len() as u64;
    if size > THEME_FILE_LIMIT {
        return Err(EngineError::ColorThemeTooLarge {
            bytes: size,
            max: THEME_FILE_LIMIT,
        });
    }
    let value: Value =
        serde_json::from_slice(bytes).map_err(|e| EngineError::ColorThemeSyntax {
            line: e.line() as u64,
            column: e.column() as u64,
        })?;
    let empty = Map::new();
    let root = value.as_object().unwrap_or(&empty);

    let schema = root.get("schema").and_then(Value::as_str).unwrap_or("");
    if schema != THEME_SCHEMA {
        return Err(EngineError::ColorThemeSchemaUnsupported {
            schema: schema.to_owned(),
        });
    }
    let name = root
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .ok_or(EngineError::ColorThemeNameMissing)?;
    let author = root
        .get("author")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(str::to_owned);

    let mut diags = Vec::new();
    let light = variant(root, "light", &mut diags);
    let dark = variant(root, "dark", &mut diags);
    if light.is_none() && dark.is_none() {
        return Err(EngineError::ColorThemeNoVariant);
    }
    let def = ThemeDef {
        schema: THEME_SCHEMA.to_owned(),
        name: name.to_owned(),
        author,
        light,
        dark,
    };
    Ok((def, diags))
}

/// `def` as a theme file: pretty JSON, keys in file order, colours sorted, ending in `\n`.
pub fn normalized_json(def: &ThemeDef) -> String {
    // Strings and string-keyed maps only: serializing cannot fail.
    let mut text = serde_json::to_string_pretty(def).unwrap_or_default();
    text.push('\n');
    text
}

/// Variant `which` of the theme, keeping only valid entries; a warning per dropped entry.
fn variant(
    root: &Map<String, Value>,
    which: &str,
    diags: &mut Vec<Diagnostic>,
) -> Option<ThemeVariant> {
    let object = root.get(which)?.as_object()?;
    let mut out = ThemeVariant::default();

    if let Some(colors) = object.get("colors").and_then(Value::as_object) {
        for (key, raw) in colors {
            if !THEME_COLOR_KEYS.contains(&key.as_str()) {
                diags.push(
                    Diagnostic::new(
                        "color_theme.unknown_key",
                        format!("Theme {which}: unknown colour {key} was ignored."),
                    )
                    .arg("variant", which)
                    .arg("key", key),
                );
                continue;
            }
            match raw.as_str().and_then(normalize_color) {
                Some(color) => {
                    out.colors.insert(key.clone(), color);
                }
                None => {
                    let value = raw.as_str().map_or_else(|| raw.to_string(), str::to_owned);
                    diags.push(
                        Diagnostic::new(
                            "color_theme.invalid_color",
                            format!("Theme {which}: colour {key} has an invalid value {value}."),
                        )
                        .arg("variant", which)
                        .arg("key", key)
                        .arg("value", value),
                    );
                }
            }
        }
    }

    if let Some(fonts) = object.get("fonts").and_then(Value::as_object) {
        let ThemeFonts { ui, mono } = &mut out.fonts;
        for (key, slot) in [("ui", ui), ("mono", mono)] {
            let Some(raw) = fonts.get(key) else { continue };
            match font_list(raw) {
                Some(names) => *slot = names,
                None => diags.push(
                    Diagnostic::new(
                        "color_theme.invalid_font",
                        format!("Theme {which}: font list {key} is invalid and was ignored."),
                    )
                    .arg("variant", which)
                    .arg("key", key),
                ),
            }
        }
    }

    for (fg, bg) in CONTRAST_PAIRS {
        let (Some(fore), Some(back)) = (out.colors.get(*fg), out.colors.get(*bg)) else {
            continue;
        };
        let (Some(fore), Some(back)) = (opaque_rgb(fore), opaque_rgb(back)) else {
            continue;
        };
        let ratio = contrast_ratio(fore, back);
        if ratio < MIN_CONTRAST {
            let pair = format!("{fg}/{bg}");
            let ratio = format!("{ratio:.1}");
            diags.push(
                Diagnostic::new(
                    "color_theme.low_contrast",
                    format!("Theme {which}: {pair} contrast is only {ratio}:1."),
                )
                .arg("variant", which)
                .arg("pair", pair)
                .arg("ratio", ratio),
            );
        }
    }

    Some(out)
}

/// The font names of `raw` when it is a list of 1 to 4 valid family names.
fn font_list(raw: &Value) -> Option<Vec<String>> {
    let items = raw.as_array()?;
    if items.is_empty() || items.len() > MAX_FONTS {
        return None;
    }
    items
        .iter()
        .map(|item| {
            item.as_str()
                .filter(|name| FONT_NAME.as_ref().is_some_and(|re| re.is_match(name)))
                .map(str::to_owned)
        })
        .collect()
}

/// `value` as stored when it is a valid colour: hex lowercased, other forms trimmed.
fn normalize_color(value: &str) -> Option<String> {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    if FORBIDDEN.iter().any(|bad| lower.contains(bad)) {
        return None;
    }
    rgba(&lower)?;
    Some(if lower.starts_with('#') {
        lower
    } else {
        value.to_owned()
    })
}

/// sRGB channels and alpha, each in [0, 1], of a hex, `rgb()` or `rgba()` colour.
fn rgba(value: &str) -> Option<[f64; 4]> {
    if let Some(hex) = value.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let digits: Vec<u8> = match hex.len() {
            3 | 4 => hex.bytes().flat_map(|b| [b, b]).collect(),
            6 | 8 => hex.bytes().collect(),
            _ => return None,
        };
        let mut out = [1.0; 4];
        for (slot, pair) in out.iter_mut().zip(digits.chunks(2)) {
            let text = std::str::from_utf8(pair).ok()?;
            *slot = f64::from(u8::from_str_radix(text, 16).ok()?) / 255.0;
        }
        return Some(out);
    }
    let (args, with_alpha) = if let Some(rest) = value.strip_prefix("rgba(") {
        (rest, true)
    } else {
        (value.strip_prefix("rgb(")?, false)
    };
    let parts: Vec<&str> = args.strip_suffix(')')?.split(',').map(str::trim).collect();
    if parts.len() != if with_alpha { 4 } else { 3 } {
        return None;
    }
    let mut out = [1.0; 4];
    for (slot, part) in out.iter_mut().zip(&parts[..3]) {
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let channel: u16 = part.parse().ok()?;
        if channel > 255 {
            return None;
        }
        *slot = f64::from(channel) / 255.0;
    }
    if with_alpha {
        let alpha = parts[3];
        if alpha.is_empty() || !alpha.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return None;
        }
        let alpha: f64 = alpha.parse().ok()?;
        if !(0.0..=1.0).contains(&alpha) {
            return None;
        }
        out[3] = alpha;
    }
    Some(out)
}

/// sRGB channels of a stored colour that is fully opaque.
fn opaque_rgb(value: &str) -> Option<[f64; 3]> {
    let [r, g, b, a] = rgba(&value.to_ascii_lowercase())?;
    (a == 1.0).then_some([r, g, b])
}

/// WCAG 2.x relative luminance.
fn luminance([r, g, b]: [f64; 3]) -> f64 {
    let linear = |c: f64| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// WCAG 2.x contrast ratio of two opaque colours.
fn contrast_ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests;
