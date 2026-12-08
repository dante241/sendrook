//! AC-09 (curl-family excluded: reqwest, fetch, requests, Go net/http) and AC-10
//! (HTTPie, wget, PHP, Java, C#, Swift, Kotlin) through `export::snippet::render`:
//! goldens of the 7 common cases, literals decoded by an independent per-language
//! oracle, form order + duplicates, absolute file paths, unsupported settings/auth/headers
//! as comment + warning.

use std::path::{Path, PathBuf};

use sendrook_import::export::snippet::render;
use sendrook_model::{
    ClientCert, ResolvedBody, ResolvedPart, ResolvedPartValue, ResolvedRequest, SnippetLang,
    WireAuth,
};

use crate::common::cases;
use crate::helpers::*;

const UC17: [&str; 4] = ["rust-reqwest", "js-fetch", "python-requests", "go-nethttp"];
const UC66_A: [&str; 4] = ["httpie", "wget", "php", "kotlin"];
const UC66_B: [&str; 3] = ["java", "csharp", "swift"];
const CASES: [&str; 7] = [
    "get",
    "json_post",
    "form_dup_keys",
    "multipart_file",
    "binary",
    "unicode_quotes",
    "head",
];
/// The hard string of AC-09.b: quote, backslash, `$`, braces, newline, non-ASCII.
const HARD: &str = "a\"b\\c$d{e}\né";

fn lang(id: &str) -> SnippetLang {
    SnippetLang::ALL
        .into_iter()
        .zip(SnippetLang::ALL)
        .find_map(|(probe, l)| (probe.id() == id).then_some(l))
        .unwrap_or_else(|| panic!("no SnippetLang {id}"))
}

fn text(id: &str, r: &ResolvedRequest) -> String {
    render(lang(id), r).text
}

fn golden_path(id: &str, case: &str) -> PathBuf {
    shared_fixture(&format!("snippet/{id}/{case}.txt"))
}

fn golden(id: &str, case: &str) -> String {
    let path = golden_path(id, case);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The workspace root the goldens were rendered with: the path before `/files/r.png`
/// in the `multipart_file` golden (`cases(root)` puts the part at `<root>/files/r.png`).
fn golden_root(id: &str) -> PathBuf {
    let g = golden(id, "multipart_file");
    let at = g
        .find("/files/r.png")
        .unwrap_or_else(|| panic!("{id}/multipart_file.txt has no <root>/files/r.png"));
    let start = g[..at]
        .rfind(|c: char| matches!(c, '\'' | '"' | '@' | '=' | ' ' | '(' | '`' | '\n' | '<'))
        .map_or(0, |p| p + 1);
    PathBuf::from(&g[start..at])
}

fn assert_goldens(langs: &[&str]) {
    for id in langs {
        let root = golden_root(id);
        let all = cases(&root);
        for case in CASES {
            let (_, r) = all
                .iter()
                .find(|(n, _)| *n == case)
                .unwrap_or_else(|| panic!("common::cases lacks {case}"));
            assert_eq!(text(id, r), golden(id, case), "{id}/{case}.txt");
        }
    }
}

fn hard_request(body: &str) -> ResolvedRequest {
    let mut r = resolved("POST", "https://x.test/echo");
    r.body = raw_text(body);
    r
}

fn file_part(path: &str) -> ResolvedPart {
    ResolvedPart {
        name: "receipt".into(),
        value: ResolvedPartValue::File {
            path: PathBuf::from(path),
            file_name: "r.png".into(),
            content_type: None,
        },
    }
}

fn digest() -> WireAuth {
    WireAuth::Digest {
        username: "alice".into(),
        password: "digest-pw-9".into(),
        algorithm: None,
        qop: None,
    }
}

#[test]
fn ac09_a_four_languages_match_goldens() {
    assert_goldens(&UC17);
}

#[test]
fn ac09_b_hard_literal_decodes_back_in_every_language() {
    let r = hard_request(HARD);
    for id in UC17 {
        let t = text(id, &r);
        assert!(
            has_literal(id, &t, HARD),
            "{id}: no literal decoding to {HARD:?} in\n{t}"
        );
    }
}

#[test]
fn ac09_c_form_keeps_order_and_duplicate_keys() {
    let mut r = resolved("POST", "https://x.test/f");
    r.body = form(&[("a", "1"), ("a", "2")]);
    let py = text("python-requests", &r);
    assert!(py.contains("data=[(\"a\", \"1\"), (\"a\", \"2\")]"), "{py}");

    r.body = form(&[("dupkey", "v1x"), ("other", "o"), ("dupkey", "v2x")]);
    for id in UC17 {
        let t = text(id, &r);
        assert!(
            t.matches("dupkey").count() >= 2,
            "{id}: duplicate key lost\n{t}"
        );
        let (one, two) = (t.find("v1x"), t.find("v2x"));
        assert!(
            one.is_some() && two.is_some() && one < two,
            "{id}: order lost\n{t}"
        );
    }
}

#[test]
fn ac09_d_multipart_and_binary_use_absolute_paths() {
    let abs = format!("{}/files/r.png", root_path().display());
    let mut multipart = resolved("POST", "https://x.test/m");
    multipart.body = ResolvedBody::Multipart(vec![file_part(&abs)]);
    let mut binary = resolved("POST", "https://x.test/b");
    binary.body = ResolvedBody::Binary(Path::new(&abs).to_path_buf());
    for id in UC17 {
        for r in [&multipart, &binary] {
            let t = text(id, r);
            assert!(t.contains(&abs), "{id}: no absolute path {abs}\n{t}");
        }
    }
}

#[test]
fn ac09_e_unsupported_setting_and_auth_comment_and_warn() {
    let mut r = resolved("GET", "https://x.test/c");
    r.settings.client_cert = Some(ClientCert::new("/ws/c.pem", "/ws/k.pem"));
    let s = render(lang("js-fetch"), &r);
    let w = warning_where(
        &s.warnings,
        "export.setting_unsupported",
        "setting",
        "client_cert",
    );
    assert_eq!(arg(w, "lang"), "js-fetch");
    assert!(s.text.contains("//"), "no comment line\n{}", s.text);

    let mut r = resolved("GET", "https://x.test/d");
    r.auth = digest();
    let s = render(lang("rust-reqwest"), &r);
    let w = warning_where(&s.warnings, "export.auth_unsupported", "auth", "digest");
    assert_eq!(arg(w, "lang"), "rust-reqwest");
    assert!(s.text.contains("//"), "no comment line\n{}", s.text);
    assert!(!s.text.contains("digest-pw-9"), "{}", s.text);
}

#[test]
fn ac10_a_httpie_wget_php_kotlin_match_goldens() {
    assert_goldens(&UC66_A);
}

#[test]
fn ac10_b_java_csharp_swift_match_goldens() {
    assert_goldens(&UC66_B);
}

#[test]
fn ac10_c_literals_decode_in_seven_languages_with_language_rules() {
    let r = hard_request(HARD);
    for id in UC66_A.iter().chain(UC66_B.iter()) {
        let t = text(id, &r);
        assert!(
            has_literal(id, &t, HARD),
            "{id}: no literal decoding to {HARD:?} in\n{t}"
        );
    }

    let kotlin = text("kotlin", &hard_request("price $5"));
    assert!(kotlin.contains("\"price \\$5\""), "{kotlin}");

    let php = text("php", &r);
    assert!(
        php.contains("'a\"b"),
        "PHP uses single quotes without escaping \"\n{php}"
    );

    let csharp = text("csharp", &r);
    assert!(
        csharp.contains("@\"a\"\"b"),
        "C# verbatim with \"\"\n{csharp}"
    );

    let interp = "p\\(q)";
    let swift = text("swift", &hard_request(interp));
    assert!(
        has_literal("swift", &swift, interp),
        "Swift \\( must not interpolate\n{swift}"
    );
}

#[test]
fn ac10_d_forbidden_headers_wget_multipart_and_httpie_digest() {
    let mut r = resolved("GET", "https://x.test/h");
    r.headers = vec![
        typed("Host", "h.test"),
        typed("Connection", "close"),
        typed("Content-Length", "5"),
        typed("X-Ok", "1"),
    ];
    let s = render(lang("java"), &r);
    for name in ["Host", "Connection", "Content-Length"] {
        let w = warning_where(&s.warnings, "export.header_unsupported", "name", name);
        assert_eq!(arg(w, "lang"), "java");
    }
    assert!(s.text.contains("X-Ok"), "{}", s.text);

    let mut m = resolved("POST", "https://x.test/m");
    m.body = ResolvedBody::Multipart(vec![file_part("/ws/files/r.png")]);
    let s = render(lang("wget"), &m);
    let w = warning_where(
        &s.warnings,
        "export.setting_unsupported",
        "setting",
        "multipart",
    );
    assert_eq!(arg(w, "lang"), "wget");

    let mut d = resolved("GET", "https://x.test/d");
    d.auth = digest();
    let t = squash(&text("httpie", &d));
    assert!(t.contains("-A digest -a 'alice:***'"), "{t}");
    assert!(!t.contains("digest-pw-9"), "{t}");
}
