//! HTTP Basic (RFC 7617) vectors.

use sendrook_auth::basic::header_value;

#[test]
fn ac12_i_basic_ascii() {
    assert_eq!(header_value("u", "p"), "Basic dTpw");
}

#[test]
fn ac12_i_basic_unicode_username_is_utf8() {
    assert_eq!(header_value("ñ", "p"), "Basic w7E6cA==");
}

#[test]
fn ac12_i_basic_rfc7617_examples() {
    // RFC 7617 §2 and §2.1 (UTF-8 charset).
    assert_eq!(
        header_value("Aladdin", "open sesame"),
        "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
    );
    assert_eq!(header_value("test", "123£"), "Basic dGVzdDoxMjPCow==");
}
