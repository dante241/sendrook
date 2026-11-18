//! AC-09.b (Rust): `tokenize` matches the fixture shared with the TS tokenizer.
//! Fixture offsets are UTF-16; Rust spans are converted with `utf16_span`.

use sendrook_model::{Extra, from_yaml, utf16_span};
use sendrook_template::{TokenKind, tokenize};

fn kind_name(k: TokenKind) -> &'static str {
    match k {
        TokenKind::Variable => "variable",
        TokenKind::Dynamic => "dynamic",
        TokenKind::Env => "env",
        TokenKind::Response => "response",
        TokenKind::InvalidResponse => "invalid_response",
        TokenKind::Invalid => "invalid",
    }
}

#[test]
fn ac09_b_tokenize_matches_the_shared_fixture() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/tokens.json");
    let text = std::fs::read_to_string(path).expect("fixture");
    // JSON is YAML; `Extra` is a JSON object map.
    let cases: Vec<Extra> = from_yaml(&text).expect("fixture parses");
    assert!(cases.len() >= 20, "{} cases", cases.len());
    for case in &cases {
        let input = case["input"].as_str().expect("input");
        let want: Vec<(String, String, u64, u64)> = case["tokens"]
            .as_array()
            .expect("tokens")
            .iter()
            .map(|t| {
                (
                    t["kind"].as_str().expect("kind").to_string(),
                    t["name"].as_str().expect("name").to_string(),
                    t["start"].as_u64().expect("start"),
                    t["end"].as_u64().expect("end"),
                )
            })
            .collect();
        let got: Vec<(String, String, u64, u64)> = tokenize(input)
            .into_iter()
            .map(|t| {
                let (s, e) = utf16_span(input, t.start, t.end);
                (
                    kind_name(t.kind).to_string(),
                    t.name,
                    u64::from(s),
                    u64::from(e),
                )
            })
            .collect();
        assert_eq!(got, want, "input {input:?}");
    }
}
