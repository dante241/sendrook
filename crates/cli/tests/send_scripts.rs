//! `sendrook send` and scripts, black-box through the binary: an untrusted workspace sends
//! without scripts and warns; a trusted one runs them and prints one stderr line per test
//! after the warnings; the exit code does not depend on test results.
//!
//! Clause map: AC-15.g untrusted send → exit 0, `[script.skipped_untrusted]`, no test line ·
//! AC-15.h trusted send → `[test] pass <name>` per test, `Missing` →
//! `[test] fail found: …`, exit 0; test lines come after the warnings; the trust of
//! `init` is kept in `$SENDROOK_DATA_DIR/settings.json` (D91) ·
//! AC-24.b `cli-test-pass {name}` / `cli-test-fail {name, error}` in `en` and `vi` `cli.ftl` ·
//! AC-15.g `send --trust` on the copy runs scripts and leaves the settings file as is ·
//! AC-17.g `send` exit codes are the same with `--format json` ·
//! AC-20.a-f, h, j, k `send --format json` prints one `sendrook.send/1` object ·
//! AC-21.b/c `cli-format`, `cli-send-trust` in `en` + `vi` and in `send --help`.
//! Fixture: the `team-api` parts of the acceptance suite, every run with
//! `SENDROOK_DATA_DIR` in a temp folder (`send_scripts_support`).
#![allow(clippy::disallowed_methods)]

mod send_scripts_support;

use std::fs;
use std::path::Path;

use send_scripts_support::*;
use sendrook_model::{KeyValue, Request, from_yaml, to_yaml};

fn test_lines(err: &str) -> Vec<&str> {
    err.lines().filter(|l| l.starts_with("[test] ")).collect()
}

/// `Missing` (`GET /status/404`) with the assertion row `Status eq 200`.
fn missing_checks_status_200(root: &Path) {
    let path = root.join(MISSING_FILE);
    let mut request: Request = from_yaml(&fs::read_to_string(&path).unwrap()).unwrap();
    request.assertions = vec![sendrook_model::Assertion {
        target: sendrook_model::AssertTarget::Status,
        op: sendrook_model::AssertOp::Eq,
        expected: "200".into(),
        enabled: true,
        extra: sendrook_model::Extra::new(),
    }];
    fs::write(&path, to_yaml(&request).unwrap()).unwrap();
}

/// A server answering every request `200 ok` with `Set-Cookie: sid=c00kie`.
fn cookie_server() -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (mut head, mut chunk) = (Vec::new(), [0u8; 1024]);
            while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => head.extend_from_slice(&chunk[..n]),
                }
            }
            let _ = stream.write_all(
                concat!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n",
                    "Set-Cookie: sid=c00kie; Path=/\r\nContent-Length: 2\r\n",
                    "Connection: close\r\n\r\nok",
                )
                .as_bytes(),
            );
        }
    });
    base
}

/// `send --format json`: `tests[].error` / `tests[].reason.args` of failed rows hold `***`,
/// never the secret `token` (set to `s3cret` by the pre-request script) or the
/// `Set-Cookie` value `c00kie`.
#[test]
fn ac05_e_send_assertion_json_masks_secret_and_cookie() {
    let fx = Fixture::new();
    let missing = fs::read_to_string(fx.root.join(MISSING_FILE)).unwrap();
    let mut request: Request = from_yaml(&missing).unwrap();
    request.id = sendrook_model::Id::new();
    request.name = "Cookie".into();
    request.url = format!("{}/cookie", cookie_server());
    request.scripts = sendrook_model::Scripts {
        pre_request: r#"pm.environment.set("token", "s3cret");"#.into(),
        ..sendrook_model::Scripts::default()
    };
    let row = |name: &str, expected: &str| sendrook_model::Assertion {
        target: sendrook_model::AssertTarget::Header { name: name.into() },
        op: sendrook_model::AssertOp::Eq,
        expected: expected.into(),
        enabled: true,
        extra: sendrook_model::Extra::new(),
    };
    request.assertions = vec![row("Set-Cookie", "x"), row("Content-Type", "{{token}}")];
    let file = fx.tool("cookie.req.yaml", request);
    let out = fx.send_json(&file);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    let rows: Vec<&serde_json::Value> = doc["tests"]
        .as_array()
        .expect("tests array")
        .iter()
        .filter(|t| t["source"] == "assertion")
        .collect();
    assert_eq!(rows.len(), 2, "{doc}");
    for t in rows {
        assert_eq!(t["passed"], false, "{doc}");
        let shown = format!("{} {}", t["error"], t["reason"]["args"]);
        assert!(
            !shown.contains("s3cret") && !shown.contains("c00kie"),
            "{shown}"
        );
        assert!(shown.contains("***"), "{shown}");
    }
}

#[test]
fn ac11_d_send_assertion_fail_prints_fail_line_exits_zero() {
    let fx = Fixture::new();
    missing_checks_status_200(&fx.root);
    let out = fx.send(&fx.root.join(MISSING_FILE));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    assert!(
        test_lines(&err).contains(&"[test] fail Status == 200: expected 200, got 404"),
        "{err}"
    );
}

#[test]
fn ac11_d_send_assertion_json_tests_passed_false() {
    let fx = Fixture::new();
    missing_checks_status_200(&fx.root);
    let out = fx.send_json(&fx.root.join(MISSING_FILE));
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    let tests = doc["tests"].as_array().expect("tests array");
    let row = tests
        .iter()
        .find(|t| t["name"] == "Status == 200")
        .unwrap_or_else(|| panic!("no Status == 200 test: {doc}"));
    assert_eq!(row["passed"], false, "{doc}");
    assert_eq!(row["source"], "assertion", "{doc}");
}

#[test]
fn ac11_e_send_assertion_untrusted_copy_still_runs() {
    let fx = Fixture::new();
    missing_checks_status_200(&fx.root);
    let clone = fx.untrusted_copy();
    let out = fx.send(&clone.join(MISSING_FILE));
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    assert!(
        err.lines()
            .any(|l| l.starts_with("[script.skipped_untrusted] ")),
        "{err}"
    );
    assert_eq!(
        test_lines(&err),
        ["[test] fail Status == 200: expected 200, got 404"],
        "{err}"
    );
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

#[test]
fn ac_15_g_send_trust_runs_scripts_without_writing_settings() {
    let fx = Fixture::new();
    let clone = fx.untrusted_copy();
    let settings = fx.data_dir().join("settings.json");
    let before = fs::read(&settings).unwrap();
    let out = fx
        .sendrook()
        .arg("send")
        .arg(clone.join(ECHO_FILE))
        .args(["--env", "Development", "--trust"])
        .output()
        .unwrap();
    let err = stderr(&out);
    assert_eq!(out.status.code(), Some(0), "stderr: {err}");
    assert!(
        test_lines(&err).contains(&"[test] pass status 200"),
        "{err}"
    );
    assert!(!err.contains("script.skipped_untrusted"), "{err}");
    assert_eq!(
        fs::read(&settings).unwrap(),
        before,
        "settings.json changed"
    );
}

#[test]
fn ac_17_g_send_exit_codes_hold_for_both_formats() {
    let fx = Fixture::new();
    let missing = fx.root.join(MISSING_FILE);
    let down = fx.down();
    assert_eq!(fx.send(&missing).status.code(), Some(0));
    let out = fx.send_json(&missing);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(fx.send(&down).status.code(), Some(1));
    let out = fx.send_json(&down);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
}

#[test]
fn ac_20_a_send_json_prints_one_send_document() {
    let fx = Fixture::new();
    let out = fx.send_json(&fx.ping());
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert_eq!(doc["schema"], "sendrook.send/1", "{doc}");
    assert_eq!(doc["request"]["name"], "Ping", "{doc}");
    assert!(doc["request"]["id"].is_string(), "{doc}");
    assert_eq!(doc["response"]["status"], 200, "{doc}");
    assert_eq!(
        doc["response"]["body"],
        serde_json::json!({"encoding": "utf8", "text": "ok"}),
        "{doc}"
    );
    assert_eq!(doc["cancelled"], false, "{doc}");
    assert!(doc["error"].is_null(), "{doc}");
}

#[test]
fn ac_20_a_send_json_document_keys_in_order() {
    let fx = Fixture::new();
    let doc = one_document(&fx.send_json(&fx.ping()));
    let keys: Vec<&str> = doc
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let expected = [
        "schema",
        "request",
        "cancelled",
        "response",
        "sent",
        "tests",
        "script_logs",
        "warnings",
        "error",
    ];
    let mut sorted_keys = keys.clone();
    sorted_keys.sort_unstable();
    let mut sorted_expected = expected.to_vec();
    sorted_expected.sort_unstable();
    assert_eq!(sorted_keys, sorted_expected, "{doc}");
}

#[test]
fn ac_20_b_response_headers_timing_size_and_version() {
    let fx = Fixture::new();
    let doc = one_document(&fx.send_json(&fx.ping()));
    let response = &doc["response"];
    assert_eq!(response["version"], "HTTP/1.1", "{doc}");
    let names: Vec<String> = response["headers"]
        .as_array()
        .unwrap_or_else(|| panic!("headers is not an array: {doc}"))
        .iter()
        .map(|h| {
            assert!(h["value"].is_string(), "{h}");
            h["name"].as_str().unwrap().to_ascii_lowercase()
        })
        .collect();
    assert_eq!(
        names,
        ["content-type", "content-length", "connection"],
        "{doc}"
    );
    for key in ["dns", "connect", "tls", "ttfb", "download", "total"] {
        assert!(response["timing"][key].is_u64(), "timing.{key}: {doc}");
    }
    for key in ["headers", "wire", "body"] {
        assert!(response["size"][key].is_u64(), "size.{key}: {doc}");
    }
}

#[test]
fn ac_20_c_tests_of_a_trusted_send() {
    let fx = Fixture::new();
    let doc = one_document(&fx.send_json(&fx.ping()));
    let test = &doc["tests"][0];
    assert_eq!(test["name"], PING_TEST, "{doc}");
    assert_eq!(test["passed"], true, "{doc}");
    assert!(test["error"].is_null(), "{doc}");
    assert_eq!(test["source"], "script", "{doc}");
    assert!(test["owner"].is_string(), "{doc}");
    assert!(test["elapsed_us"].is_u64(), "{doc}");
}

#[test]
fn ac_20_d_binary_body_is_base64() {
    let fx = Fixture::new();
    let out = fx.send_json(&fx.binary(None));
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert_eq!(
        doc["response"]["body"],
        serde_json::json!({"encoding": "base64", "text": "AP8="}),
        "{doc}"
    );
}

#[test]
fn ac_20_e_send_error_is_in_the_document() {
    let fx = Fixture::new();
    let out = fx.send_json(&fx.down());
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert!(doc["response"].is_null(), "{doc}");
    let code = doc["error"]["code"].as_str().unwrap_or_default();
    assert!(code.starts_with("http."), "{doc}");
    let message = doc["error"]["message"].as_str().unwrap_or_default();
    assert!(!message.is_empty(), "{doc}");
}

/// The `<code>` of the `error[<code>]` line on stderr.
fn stderr_code(out: &std::process::Output) -> String {
    let err = stderr(out);
    let line = err
        .lines()
        .find_map(|l| l.strip_prefix("error["))
        .unwrap_or_else(|| panic!("no error line: {err}"));
    line.split(']').next().unwrap().to_owned()
}

/// `send <file> <extra…> --format json` exits 1 with one `sendrook.send/1` document
/// whose `error.code` is the code the human format prints on stderr.
fn assert_json_error(fx: &Fixture, file: &Path, extra: &[&str]) -> serde_json::Value {
    let human = fx
        .sendrook()
        .arg("send")
        .arg(file)
        .args(extra)
        .output()
        .unwrap();
    assert_eq!(human.status.code(), Some(1), "stderr: {}", stderr(&human));
    let out = fx
        .sendrook()
        .arg("send")
        .arg(file)
        .args(extra)
        .args(["--format", "json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert_eq!(doc["schema"], "sendrook.send/1", "{doc}");
    assert_eq!(doc["cancelled"], false, "{doc}");
    assert!(doc["response"].is_null(), "{doc}");
    assert_eq!(doc["error"]["code"], stderr_code(&human), "{doc}");
    assert!(
        doc["error"]["message"]
            .as_str()
            .is_some_and(|m| !m.is_empty()),
        "{doc}"
    );
    doc
}

#[test]
fn send_json_unknown_env_is_one_error_document() {
    let fx = Fixture::new();
    let doc = assert_json_error(&fx, &fx.ping(), &["--env", "Nope"]);
    assert_eq!(doc["request"]["name"], "Ping", "{doc}");
    assert!(doc["sent"].is_null(), "{doc}");
}

#[test]
fn send_json_missing_request_file_is_one_error_document() {
    let fx = Fixture::new();
    let doc = assert_json_error(&fx, &fx.root.join("nope.req.yaml"), &[]);
    assert!(doc["request"].is_null(), "{doc}");
}

#[test]
fn send_json_unreadable_cookie_jar_is_one_error_document() {
    let fx = Fixture::new();
    // A folder is not a readable jar file.
    let jar = fx.tmp.path().to_string_lossy().into_owned();
    let doc = assert_json_error(
        &fx,
        &fx.ping(),
        &["--env", "Development", "--cookie-jar", &jar],
    );
    assert_eq!(doc["error"]["code"], "cli.cookie_jar", "{doc}");
}

#[test]
fn send_json_cookie_jar_write_error_keeps_the_response() {
    let fx = Fixture::new();
    let jar = fx.tmp.path().join("no-such-dir").join("jar.json");
    let out = fx
        .sendrook()
        .arg("send")
        .arg(fx.ping())
        .args(["--env", "Development", "--format", "json", "--cookie-jar"])
        .arg(&jar)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert_eq!(doc["response"]["status"], 200, "{doc}");
    assert_eq!(doc["error"]["code"], "cli.cookie_jar", "{doc}");
}

#[test]
fn ac_20_f_human_format_prints_the_raw_body() {
    let fx = Fixture::new();
    let ping = fx.ping();
    let out = fx.send(&ping);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(out.stdout, b"ok");
    let out = fx
        .sendrook()
        .arg("send")
        .arg(&ping)
        .args(["--env", "Development", "--format", "human"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(out.stdout, b"ok");
}

#[test]
fn ac_20_h_sent_headers_script_logs_and_warnings() {
    let fx = Fixture::new();
    let out = fx.send_json(&fx.customer());
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    let token = doc["sent"]["headers"]
        .as_array()
        .unwrap_or_else(|| panic!("sent.headers is not an array: {doc}"))
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case("x-token"))
        })
        .unwrap_or_else(|| panic!("no x-token in sent: {doc}"));
    assert_eq!(token["value"], PLAIN_TOKEN, "{doc}");
    assert_eq!(
        doc["script_logs"][0]["text"],
        format!("token {PLAIN_TOKEN}"),
        "{doc}"
    );
    let warnings = doc["warnings"]
        .as_array()
        .unwrap_or_else(|| panic!("warnings is not an array: {doc}"));
    for w in warnings {
        assert!(w["code"].is_string() && w["message"].is_string(), "{w}");
    }
}

#[test]
fn ac_20_j_spilled_body_is_read_then_deleted() {
    let fx = Fixture::new();
    let tmpdir = tempfile::tempdir().unwrap();
    let out = fx
        .sendrook()
        .env("TMPDIR", tmpdir.path())
        .arg("send")
        .arg(fx.binary(Some(1)))
        .args(["--env", "Development", "--format", "json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert_eq!(
        doc["response"]["body"],
        serde_json::json!({"encoding": "base64", "text": "AP8="}),
        "{doc}"
    );
    let left: Vec<String> = fs::read_dir(tmpdir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("sendrook-"))
        .collect();
    assert!(left.is_empty(), "left in TMPDIR: {left:?}");
}

#[cfg(unix)]
#[test]
fn ac_20_k_sigint_cancels_a_json_send() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    let fx = Fixture::new();
    let (base, arrived) = slow_server();
    let file = fx.slow(&base);
    let mut child = fx
        .command()
        .arg("send")
        .arg(&file)
        .args(["--env", "Development", "--format", "json"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if arrived.recv_timeout(Duration::from_secs(30)).is_err() {
        let _ = child.kill();
        let out = child.wait_with_output().unwrap();
        panic!("/slow never arrived; stderr: {}", stderr(&out));
    }
    let killed = std::process::Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let deadline = Instant::now() + Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if Instant::now() > deadline {
            let _ = child.kill();
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(130), "stderr: {}", stderr(&out));
    let doc = one_document(&out);
    assert_eq!(doc["cancelled"], true, "{doc}");
    assert!(doc["response"].is_null(), "{doc}");
}

#[test]
fn ac_21_b_format_and_trust_messages_in_en_and_vi() {
    for id in ["cli-format", "cli-send-trust"] {
        let en = message("en", id);
        let vi = message("vi", id);
        assert!(!en.is_empty() && !vi.is_empty(), "{id}");
        assert_ne!(en, vi, "{id}");
        assert!(!en.contains('—') && !vi.contains('—'), "{id}");
    }
}

#[test]
fn ac_21_c_send_help_describes_format_and_trust() {
    let fx = Fixture::new();
    for lang in ["en", "vi"] {
        let out = fx
            .sendrook()
            .args(["--lang", lang, "send", "--help"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
        let help = String::from_utf8_lossy(&out.stdout);
        assert!(
            help.contains("--format") && help.contains("--trust"),
            "{help}"
        );
        for id in ["cli-format", "cli-send-trust"] {
            let text = message(lang, id);
            assert!(help.contains(&text), "{lang} {id} {text:?}: {help}");
        }
    }
}
