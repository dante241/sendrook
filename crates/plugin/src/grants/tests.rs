use crate::{glob_valid, host_allowed};

fn globs(list: &[&str]) -> Vec<String> {
    list.iter().map(|g| (*g).to_owned()).collect()
}

/// Asserts `host_allowed(globs, url) == expected` for every `(url, expected)`.
fn check(list: &[&str], cases: &[(&str, bool)]) {
    let globs = globs(list);
    for (url, expected) in cases {
        assert_eq!(host_allowed(&globs, url), *expected, "{list:?} {url}");
    }
}

// ---- AC-16.a: a leading wildcard matches one or more whole labels ----

#[test]
fn ac16_a_a_leading_wildcard_matches_subdomains_only() {
    check(
        &["*.amazoncognito.com"],
        &[
            ("https://a.amazoncognito.com/x", true),
            ("https://a.b.amazoncognito.com", true),
            ("https://amazoncognito.com", false),
            ("https://A.AmazonCognito.COM:8443/", true),
            ("https://xamazoncognito.com", false),
            ("https://a.amazoncognito.com.evil.test/", false),
        ],
    );
}

// ---- AC-16.b: an inner wildcard ----

#[test]
fn ac16_b_an_inner_wildcard_matches_at_its_position_only() {
    check(
        &["cognito-idp.*.amazonaws.com"],
        &[
            ("https://cognito-idp.eu-west-1.amazonaws.com", true),
            ("https://cognito-idp.amazonaws.com", false),
            ("https://x.cognito-idp.eu.amazonaws.com", false),
            ("https://cognito-idpx.eu.amazonaws.com", false),
        ],
    );
}

// ---- AC-16.c: IPs and plain names match only themselves ----

#[test]
fn ac16_c_an_ip_matches_only_itself_on_any_port() {
    check(
        &["127.0.0.1"],
        &[
            ("http://127.0.0.1:9/", true),
            ("https://127.0.0.1/x", true),
            ("http://127.0.0.2/", false),
        ],
    );
}

#[test]
fn ac16_c_a_wildcard_never_matches_an_ip() {
    check(
        &["*.0.0.1", "*.0.1", "*.1"],
        &[("http://127.0.0.1/", false), ("http://10.0.0.1:8/", false)],
    );
}

#[test]
fn ac16_c_localhost_matches_itself() {
    check(
        &["localhost"],
        &[
            ("http://localhost:1/", true),
            ("http://LOCALHOST/", true),
            ("http://a.localhost/", false),
        ],
    );
}

#[test]
fn ac16_c_any_matching_glob_of_the_list_allows() {
    check(
        &["localhost", "*.amazoncognito.com"],
        &[
            ("https://a.amazoncognito.com", true),
            ("http://localhost/", true),
            ("http://127.0.0.1/", false),
        ],
    );
}

// ---- AC-16.d: schemes, unparsable URLs, empty lists and glob validity ----

#[test]
fn ac16_d_only_http_and_https_are_allowed() {
    for list in [&["*.amazoncognito.com"][..], &["127.0.0.1"], &["localhost"]] {
        check(
            list,
            &[
                ("ftp://a.amazoncognito.com", false),
                ("ftp://127.0.0.1/", false),
                ("file:///etc/passwd", false),
                ("ws://localhost/", false),
                ("not a url", false),
                ("", false),
            ],
        );
    }
}

#[test]
fn ac16_d_an_empty_list_allows_nothing() {
    check(
        &[],
        &[
            ("https://a.amazoncognito.com/x", false),
            ("http://127.0.0.1/", false),
        ],
    );
}

#[test]
fn ac16_d_wildcards_over_the_last_two_labels_are_invalid() {
    for glob in ["*", "*.com", "a.*", "a.*.com", "*.*", "x.com.*"] {
        assert!(!glob_valid(glob), "{glob:?}");
    }
}

#[test]
fn ac16_d_specific_globs_are_valid() {
    for glob in [
        "*.x.com",
        "*.amazoncognito.com",
        "cognito-idp.*.amazonaws.com",
        "localhost",
        "127.0.0.1",
        "api.example.test",
    ] {
        assert!(glob_valid(glob), "{glob:?}");
    }
}

// ---- AC-16.e: the host is the one `url::Url` parses ----

#[test]
fn ac16_e_userinfo_is_not_the_host() {
    check(
        &["*.amazoncognito.com"],
        &[("http://user@a.amazoncognito.com/", true)],
    );
    check(
        &["127.0.0.1"],
        &[
            ("http://evil.test\\@127.0.0.1/", false),
            ("http://evil.test#@127.0.0.1/", false),
        ],
    );
}

#[test]
fn ac16_e_a_backslash_ends_the_authority() {
    check(&["127.0.0.1"], &[("http://127.0.0.1\\@evil.test/", true)]);
}

#[test]
fn ac16_e_a_suffix_or_trailing_dot_does_not_match() {
    check(&["127.0.0.1"], &[("http://127.0.0.1.evil.test/", false)]);
    check(&["localhost"], &[("http://localhost./", false)]);
    check(
        &["*.amazoncognito.com"],
        &[("https://a.amazoncognito.com./", false)],
    );
}

// ---- AR-71: no panic on any input ----

#[test]
fn ac16_ar71_odd_inputs_never_panic() {
    let odd = [
        "", ".", "..", "*", "**", "*.", ".*", "a..b", "*..com", "é.com", "[::1]", "a.*.*",
    ];
    for glob in odd {
        let _ = glob_valid(glob);
        let _ = host_allowed(&globs(&[glob]), "http://[::1]/");
        let _ = host_allowed(&globs(&[glob]), "https://a..b/");
    }
}
