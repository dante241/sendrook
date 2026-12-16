//! Unit tests of the masked context.
//!
//! Clause map:
//! - AC-09.f: `mask_leaks` masks a JWT in free text and counts it; text matching no
//!   pattern stays as it is with count `0`

use super::mask_leaks;

#[test]
fn ac09_f_mask_leaks_masks_a_jwt_in_free_text_and_counts_it() {
    assert_eq!(
        mask_leaks("see eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl now"),
        ("see *** now".to_owned(), 1)
    );
}

#[test]
fn ac09_f_mask_leaks_keeps_text_without_a_match() {
    let text = "POST http://127.0.0.1:8080/post\nX-Api-Key: ***\n→ 200 OK";
    assert_eq!(mask_leaks(text), (text.to_owned(), 0));
}

#[test]
fn ac09_f_mask_leaks_masks_a_whole_pem_private_key() {
    let pem =
        "-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0BAQEFAASC\n-----END PRIVATE KEY-----";
    let (text, count) = mask_leaks(&format!("key:\n{pem}\nafter"));
    assert_eq!(text, "key:\n***\nafter");
    assert_eq!(count, 1);
}

#[test]
fn ac09_f_mask_leaks_masks_an_escaped_pem_in_json_and_a_cut_one() {
    let json = r#"{"private_key":"-----BEGIN RSA PRIVATE KEY-----\nMIIEvQIBADANBgkqhkiG9w0B\n-----END RSA PRIVATE KEY-----\n","id":1}"#;
    let (text, _) = mask_leaks(json);
    assert_eq!(text, r#"{"private_key":"***","id":1}"#);
    let (text, _) = mask_leaks("x -----BEGIN EC PRIVATE KEY-----\nMHcCAQEEIBkg\n[truncated]");
    assert_eq!(text, "x ***");
}

#[test]
fn ac09_f_mask_leaks_masks_a_private_key_field_of_any_shape() {
    let json =
        r#"{"privateKey": "MIIEvQIBADANBgkqhkiG9w0B\"x", "client_private_key":"abc","name":"n"}"#;
    let (text, count) = mask_leaks(json);
    assert_eq!(
        text,
        r#"{"privateKey": "***", "client_private_key":"***","name":"n"}"#
    );
    assert_eq!(count, 2);
}
