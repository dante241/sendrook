//! The CLI prints no human text written in Rust: the format string of every print
//! macro in `src/` has no letters outside `{…}` placeholders, except protocol
//! tokens (`error[`, `HTTP/`). Human text comes from `locales/<lang>/cli.ftl`.

use std::fs;
use std::path::{Path, PathBuf};

const PRINT_MACROS: &[&str] = &[
    "println!",
    "eprintln!",
    "print!",
    "eprint!",
    "writeln!",
    "write!",
];
const PROTOCOL_TOKENS: &[&str] = &["error[", "HTTP/"];

/// `(line, format string)` of every print macro call with a string literal.
fn format_strings(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for mac in PRINT_MACROS {
        for (start, _) in src.match_indices(mac) {
            let before = src[..start].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let call = &src[start + mac.len()..];
            let Some(args) = call.strip_prefix('(') else {
                continue;
            };
            // The format string is the first literal before the closing parenthesis.
            let Some(quote) = args.find('"').filter(|q| !args[..*q].contains(')')) else {
                continue;
            };
            let mut literal = String::new();
            let mut chars = args[quote + 1..].chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => {
                        chars.next();
                        literal.push(' ');
                    }
                    '"' => break,
                    _ => literal.push(c),
                }
            }
            out.push((src[..start].lines().count(), literal));
        }
    }
    out
}

/// The human text of a format string, if any: what is left after removing
/// placeholders and protocol tokens, when it has a letter.
fn human_text(format: &str) -> Option<String> {
    let mut text = String::new();
    let mut depth = 0;
    for c in format.chars() {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ if depth == 0 => text.push(c),
            _ => {}
        }
    }
    for token in PROTOCOL_TOKENS {
        text = text.replace(token, "");
    }
    text.chars()
        .any(char::is_alphabetic)
        .then(|| text.trim().to_owned())
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn cli_sources_print_no_hardcoded_text() {
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(!files.is_empty());
    let mut violations = Vec::new();
    for file in files {
        let src = fs::read_to_string(&file).unwrap();
        for (line, format) in format_strings(&src) {
            if let Some(text) = human_text(&format) {
                violations.push(format!("{}:{line}: {text:?}", file.display()));
            }
        }
    }
    assert!(violations.is_empty(), "{violations:#?}");
}

#[test]
fn scanner_reports_text_but_not_placeholders_or_protocol_tokens() {
    let src = "fn f() {\n    eprintln!(\"error[{}]: {}\", c, m);\n    writeln!(out, \"HTTP/1.1 {} {}\", s, r)?;\n    println!(\"cancelled\");\n    eprintln!(\"{}\", t.message(\"cli-x\"));\n}\n";
    let found: Vec<_> = format_strings(src)
        .into_iter()
        .filter_map(|(line, format)| human_text(&format).map(|text| (line, text)))
        .collect();
    assert_eq!(found, [(4, "cancelled".to_owned())]);
}
