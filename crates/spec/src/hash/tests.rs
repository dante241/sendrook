use serde_json::json;

use super::*;

#[test]
fn ac19_f_fnv1a64_known_vectors() {
    assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
    assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
}

#[test]
fn ac19_f_group_hash_is_16_lowercase_hex() {
    for value in [json!(null), json!("a"), json!([["limit", "", false, null]])] {
        let h = group_hash(&value);
        assert_eq!(h.len(), 16, "{h}");
        assert!(
            h.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "{h}"
        );
    }
}

#[test]
fn ac19_g_group_hash_of_compact_json() {
    assert_eq!(
        group_hash(&json!("a")),
        format!("{:016x}", fnv1a64(b"\"a\""))
    );
    // `params` group of `List pets` from `PETS_V1`.
    assert_eq!(
        group_hash(&json!([["limit", "", false, null]])),
        "203f3cab1f97dd42"
    );
}
