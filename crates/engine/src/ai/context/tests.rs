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
