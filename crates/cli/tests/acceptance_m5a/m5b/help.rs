//! Help of the new flags comes from `cli.ftl` (AC-21.c).

use super::support::*;

const RUN_FLAGS: [(&str, &str); 10] = [
    ("--iterations", "cli-run-iterations"),
    ("--data", "cli-run-data"),
    ("--delay-request", "cli-run-delay-request"),
    ("--bail", "cli-run-bail"),
    ("--folder", "cli-run-folder"),
    ("--trust", "cli-run-trust"),
    ("--reporter", "cli-run-reporter"),
    ("--reporter-junit-export", "cli-run-reporter-junit-export"),
    ("--reporter-json-export", "cli-run-reporter-json-export"),
    ("--format", "cli-format"),
];

fn help(fx: &Shop, args: &[&str]) -> String {
    let out = fx.sendrook().args(args).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
    squash(&stdout(&out))
}

#[test]
fn ac21_c_run_and_send_help_describe_the_new_flags() {
    let fx = Shop::new();
    let en = help(&fx, &["run", "--help"]);
    for (flag, key) in RUN_FLAGS {
        assert!(en.contains(flag), "run --help lacks {flag}:\n{en}");
        let text = squash(&ftl_message("en", key));
        assert!(
            en.contains(&text),
            "run --help lacks {key} ({text:?}):\n{en}"
        );
    }
    let vi = help(&fx, &["--lang", "vi", "run", "--help"]);
    assert_ne!(vi, en);

    let send = help(&fx, &["send", "--help"]);
    for (flag, key) in [("--format", "cli-format"), ("--trust", "cli-send-trust")] {
        assert!(send.contains(flag), "send --help lacks {flag}:\n{send}");
        let text = squash(&ftl_message("en", key));
        assert!(
            send.contains(&text),
            "send --help lacks {key} ({text:?}):\n{send}"
        );
    }
}
