//! `sendrook send` and scripts, black-box through the binary: an untrusted workspace sends
//! without scripts and warns; a trusted one runs them and prints one stderr line per test
//! after the warnings; the exit code does not depend on test results.
//!
//! Clause map: AC-15.g untrusted send → exit 0, `[script.skipped_untrusted]`, no test line ·
//! AC-15.h trusted send → `[test] pass <name>` per test, `Missing` →
//! `[test] fail found: …`, exit 0; test lines come after the warnings; the trust of
//! `init` is kept in `$SENDROOK_DATA_DIR/settings.json` (D91) ·
//! AC-24.b `cli-test-pass {name}` / `cli-test-fail {name, error}` in `en` and `vi` `cli.ftl`.
//! Fixture: the `team-api` parts of the acceptance suite, every run with
//! `SENDROOK_DATA_DIR` in a temp folder (`send_scripts_support`).

mod send_scripts_support;

use std::fs;
use std::path::Path;

use send_scripts_support::*;
use sendrook_model::{KeyValue, Request, from_yaml, to_yaml};

fn test_lines(err: &str) -> Vec<&str> {
    err.lines().filter(|l| l.starts_with("[test] ")).collect()
}

#[test]
fn ac_15_g_untrusted_send_sends_without_scripts_and_warns() {
    let fx = Fixture::new();
    let clone = fx.untrusted_copy();
    let out = fx.send(&clone.join(ECHO_FILE));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    assert!(
        err.lines()
            .any(|l| l.starts_with("[script.skipped_untrusted] ")),
        "{err}"
    );
    assert!(test_lines(&err).is_empty(), "{err}");
    let body = String::from_utf8_lossy(&out.stdout);
    assert!(body.contains("Sendrook"), "stdout: {body}");
}

#[test]
fn ac_15_h_init_keeps_settings_in_the_data_dir() {
    let fx = Fixture::new();
    let settings = fx.data_dir().join("settings.json");
    assert!(settings.is_file(), "no {}", settings.display());
}

#[test]
fn ac_15_h_trusted_send_prints_one_pass_line_per_test() {
    let fx = Fixture::new();
    let out = fx.send(&fx.root.join(ECHO_FILE));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    let mut lines = test_lines(&err);
    lines.sort_unstable();
    assert_eq!(
        lines,
        [
            "[test] pass collection ok",
            "[test] pass echoes name",
            "[test] pass status 200",
        ],
        "{err}"
    );
    assert!(!err.contains("script.skipped_untrusted"), "{err}");
}

#[test]
fn ac_15_h_failed_test_prints_fail_line_and_exits_zero() {
    let fx = Fixture::new();
    let out = fx.send(&fx.root.join(MISSING_FILE));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    assert!(
        test_lines(&err)
            .contains(&"[test] fail found: expected response to have status code 200 but got 404"),
        "{err}"
    );
}

/// `Missing` with a header naming an undefined variable, so the send has a warning.
fn missing_with_warning(root: &Path) {
    let path = root.join(MISSING_FILE);
    let mut request: Request = from_yaml(&fs::read_to_string(&path).unwrap()).unwrap();
    request.headers.push(KeyValue::new("X-Nope", "{{nope}}"));
    fs::write(&path, to_yaml(&request).unwrap()).unwrap();
}

#[test]
fn ac_15_h_test_lines_come_after_the_warnings() {
    let fx = Fixture::new();
    missing_with_warning(&fx.root);
    let out = fx.send(&fx.root.join(MISSING_FILE));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    let lines: Vec<&str> = err.lines().collect();
    let last_warning = lines
        .iter()
        .rposition(|l| l.starts_with("[template.undefined] "))
        .unwrap_or_else(|| panic!("no template.undefined warning in:\n{err}"));
    let first_test = lines
        .iter()
        .position(|l| l.starts_with("[test] "))
        .unwrap_or_else(|| panic!("no test line in:\n{err}"));
    assert!(last_warning < first_test, "{err}");
}

/// `Rotate`: its pre-request script sets the plain `lastUser` and the secret `token`
/// of `Development`; its body echoes both, so the send shows the values it used.
fn rotate_request(root: &Path) -> std::path::PathBuf {
    let missing = root.join(MISSING_FILE);
    let mut request: Request = from_yaml(&fs::read_to_string(&missing).unwrap()).unwrap();
    request.id = sendrook_model::Id::new();
    request.name = "Rotate".into();
    request.method = "POST".into();
    request.url = "{{baseUrl}}/echo".into();
    request.body = sendrook_model::Body::Raw {
        lang: sendrook_model::RawLang::Json,
        text: r#"{"u":"{{lastUser}}","t":"{{token}}"}"#.into(),
        extra: sendrook_model::Extra::new(),
    };
    request.scripts = sendrook_model::Scripts {
        pre_request: concat!(
            r#"pm.environment.set("lastUser", "cli-user"); "#,
            r#"pm.environment.set("token", "cli-" + "tok3n");"#,
        )
        .into(),
        ..sendrook_model::Scripts::default()
    };
    let path = root.join("collections/team-api/rotate.req.yaml");
    fs::write(&path, to_yaml(&request).unwrap()).unwrap();
    path
}

#[test]
fn script_variable_writes_of_a_cli_send_stay_in_memory() {
    let fx = Fixture::new();
    let file = rotate_request(&fx.root);
    let local = fx.root.join(".sendrook/local.yaml");
    let before = fs::read_to_string(&local).ok();
    let out = fx
        .sendrook()
        .env("SENDROOK_SECRET_STORE", "file")
        .env("SENDROOK_SECRETS_PASSPHRASE", "pass-phrase")
        .arg("send")
        .arg(&file)
        .args(["--env", "Development"])
        .output()
        .unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    let body = String::from_utf8_lossy(&out.stdout);
    assert!(
        body.contains(r#""u":"cli-user""#) && body.contains(r#""t":"cli-tok3n""#),
        "the send uses the values its script set: {body}"
    );
    assert_eq!(
        fs::read_to_string(&local).ok(),
        before,
        "local.yaml changed"
    );
    assert!(
        !fx.root.join(".sendrook/secrets.age").exists(),
        "the secret store was written"
    );
}

/// The `cli.ftl` message `id` of `lang`, as written in the file.
fn message(lang: &str, id: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("cli.ftl");
    let text = fs::read_to_string(path).unwrap();
    text.lines()
        .find_map(|l| l.strip_prefix(&format!("{id} = ")).map(str::to_owned))
        .unwrap_or_else(|| panic!("{lang}/cli.ftl has no {id}"))
}

#[test]
fn ac_24_b_test_line_messages_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let pass = message(lang, "cli-test-pass");
        assert!(pass.contains("{ $name }"), "{lang}: {pass}");
        let fail = message(lang, "cli-test-fail");
        assert!(
            fail.contains("{ $name }") && fail.contains("{ $error }"),
            "{lang}: {fail}"
        );
        assert!(!pass.contains('—') && !fail.contains('—'), "{lang}");
    }
}
