//! AC-06: format detection by content (not by file name), stable error codes with
//! positions, and no panic on any input.

use proptest::prelude::*;
use sendrook_import::{ImportFormat, detect, parse};

use crate::helpers::*;

const ALL_FORMATS: [ImportFormat; 7] = [
    ImportFormat::PostmanCollection,
    ImportFormat::PostmanEnvironment,
    ImportFormat::PostmanGlobals,
    ImportFormat::Insomnia4,
    ImportFormat::Insomnia5,
    ImportFormat::OpenApi3,
    ImportFormat::Curl,
];

/// `detect` + `parse` with every format; any result but a panic is fine.
fn never_panics(bytes: &[u8]) {
    let _ = detect(bytes, "x.txt");
    for format in ALL_FORMATS {
        let _ = parse(format, bytes);
    }
}

#[test]
fn ac06_a_detect_by_content_whatever_the_file_name() {
    let cases: [(&[u8], ImportFormat); 7] = [
        (
            &fixture("shop.postman_collection.json"),
            ImportFormat::PostmanCollection,
        ),
        (
            &fixture("dev.postman_environment.json"),
            ImportFormat::PostmanEnvironment,
        ),
        (
            &fixture("workspace.postman_globals.json"),
            ImportFormat::PostmanGlobals,
        ),
        (&fixture("shop.insomnia4.json"), ImportFormat::Insomnia4),
        (&fixture("shop.insomnia5.yaml"), ImportFormat::Insomnia5),
        (&fixture("petstore31.yaml"), ImportFormat::OpenApi3),
        (b"curl https://x.test/a -H 'a: b'", ImportFormat::Curl),
    ];
    for (bytes, want) in cases {
        assert_eq!(
            detect(bytes, "x.txt").unwrap_or_else(|e| panic!("{want:?}: {e:?}")),
            want
        );
    }
    assert_eq!(
        detect(&fixture("petstore.yaml"), "x.txt").unwrap(),
        ImportFormat::OpenApi3
    );
}

#[test]
fn ac06_b_unknown_har_and_empty() {
    for (bytes, name) in [
        (b"{\"a\":1}".to_vec(), "x.json"),
        (fixture("har.json"), "capture.har"),
    ] {
        let (code, _) = err_of(detect(&bytes, name));
        assert_eq!(code, "import.unknown_format", "{name}");
    }
    for bytes in [&b""[..], &b"  \n\t \r\n"[..]] {
        let (code, _) = err_of(detect(bytes, "x.txt"));
        assert_eq!(code, "import.empty", "{bytes:?}");
    }
}

#[test]
fn ac06_c_broken_json_reports_line_and_column() {
    let broken = b"{\n  \"info\": {\n    \"name\": ,\n    \"schema\": \"x\"\n  }\n}\n";
    let (code, args) = err_of(parse(ImportFormat::PostmanCollection, broken));
    assert_eq!(code, "import.json");
    assert_eq!(args.get("line").map(String::as_str), Some("3"), "{args:?}");
    let column: usize = args["column"].parse().expect("column is a decimal number");
    assert!(column > 0, "{args:?}");
}

#[test]
fn ac06_c_broken_yaml_reports_line_and_column() {
    let broken = b"type: collection.insomnia.rest/5.0\nname: [unclosed\nmeta: {\n";
    let (code, args) = err_of(parse(ImportFormat::Insomnia5, broken));
    assert_eq!(code, "import.yaml");
    let line: usize = args["line"].parse().expect("line is a decimal number");
    let column: usize = args["column"].parse().expect("column is a decimal number");
    assert!(line >= 2 && column > 0, "{args:?}");
}

#[test]
fn ac06_d_every_fixture_cut_at_multiples_of_97_never_panics() {
    let mut inputs: Vec<Vec<u8>> = std::fs::read_dir(fixture_dir())
        .unwrap()
        .map(|e| std::fs::read(e.unwrap().path()).unwrap())
        .collect();
    for name in ["chrome_bash.txt", "chrome_cmd.txt", "firefox_bash.txt"] {
        inputs.push(std::fs::read(shared_fixture(name)).unwrap());
    }
    for bytes in inputs {
        for cut in (0..=bytes.len()).step_by(97) {
            never_panics(&bytes[..cut]);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn ac06_d_random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        never_panics(&bytes);
    }

    #[test]
    fn ac06_d_random_text_never_panics(text in "[ -~\n{}\\[\\]:\"']{0,512}") {
        never_panics(text.as_bytes());
    }
}

#[test]
fn ac06_e_deep_nesting_is_json_error_not_stack_overflow() {
    let deep = "[".repeat(10_000);
    let (code, _) = err_of(parse(ImportFormat::PostmanCollection, deep.as_bytes()));
    assert_eq!(code, "import.json");
    never_panics(deep.as_bytes());
}
