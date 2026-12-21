//! Every error code and warning code has a translation key (the code with `.`
//! turned into `-`) in both `locales/en/errors.ftl` and `locales/vi/errors.ftl`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

// ---- AC-08.b, AC-28.a: assertion reasons, runner window errors, assertion warnings ----

/// Assertion failure reasons and the arguments each one carries.
const ASSERT_CODES: &[(&str, &[&str])] = &[
    ("assert.mismatch", &["actual", "op", "expected"]),
    ("assert.no_match", &["path"]),
    ("assert.header_missing", &["name"]),
    ("assert.not_a_number", &["value"]),
    ("assert.invalid_regex", &["pattern"]),
    ("assert.schema_invalid", &["errors"]),
    ("assert.no_operation", &["method", "path", "status"]),
    ("assert.spec_unsupported", &[]),
    ("assert.file", &["path"]),
    ("assert.body_too_large", &[]),
    ("assert.not_json", &[]),
];

const RUNNER_WINDOW_CODES: &[&str] = &["run.busy", "run.no_report", "run.report_write"];

const ASSERTION_WARNING_CODES: &[&str] = &["import.assertion_kept", "export.assertions_dropped"];

/// The `key = value` line of `code` in `source`.
fn message<'s>(source: &'s str, code: &str) -> &'s str {
    let key = code.replace('.', "-");
    source
        .lines()
        .find(|line| line.split_once('=').is_some_and(|(id, _)| id.trim() == key))
        .unwrap_or_else(|| panic!("no key for {code}"))
}

#[test]
fn ac08_b_eleven_assert_codes_are_error_codes_with_en_and_vi_keys() {
    let codes: Vec<&str> = ASSERT_CODES.iter().map(|(code, _)| *code).collect();
    assert_eq!(codes.len(), 11);
    let absent: Vec<&str> = codes
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .collect();
    assert!(absent.is_empty(), "ERROR_CODES lacks {absent:?}");
    for lang in ["en", "vi"] {
        let source = errors_ftl(lang);
        let gaps = missing(&codes, &source);
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
        for (code, args) in ASSERT_CODES {
            let line = message(&source, code);
            assert!(!line.contains('—'), "{lang} {code} has em dash: {line}");
            for arg in *args {
                assert!(
                    line.contains(&format!("${arg}")),
                    "{lang} {code} does not use ${arg}: {line}"
                );
            }
        }
    }
}

#[test]
fn ac28_a_runner_window_codes_and_assertion_warnings_have_en_and_vi_keys() {
    let absent: Vec<&str> = RUNNER_WINDOW_CODES
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .chain(
            ASSERTION_WARNING_CODES
                .iter()
                .copied()
                .filter(|code| !WARNING_CODES.contains(code)),
        )
        .collect();
    assert!(
        absent.is_empty(),
        "ERROR_CODES/WARNING_CODES lack {absent:?}"
    );
    for lang in ["en", "vi"] {
        let source = errors_ftl(lang);
        let mut gaps = missing(RUNNER_WINDOW_CODES, &source);
        gaps.extend(missing(ASSERTION_WARNING_CODES, &source));
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
    }
}

#[test]
fn ac28_a_runner_window_errors_have_their_code_and_args() {
    use sendrook_engine::EngineError as E;
    assert_eq!(E::RunBusy.code(), "run.busy");
    assert!(E::RunBusy.args().is_empty());
    assert_eq!(E::RunNoReport.code(), "run.no_report");
    assert!(E::RunNoReport.args().is_empty());
    let write = E::RunReportWrite {
        path: "/tmp/r/report.xml".into(),
        message: "permission denied".into(),
    };
    assert_eq!(write.code(), "run.report_write");
    let args = write.args();
    assert_eq!(args.len(), 2, "{args:?}");
    assert_eq!(
        args.get("path").map(String::as_str),
        Some("/tmp/r/report.xml")
    );
    assert_eq!(
        args.get("message").map(String::as_str),
        Some("permission denied")
    );
}

fn errors_ftl(lang: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("errors.ftl");
    fs::read_to_string(path).unwrap()
}

/// Message ids defined in `source` (an identifier at the start of a line, then `=`).
fn ids(source: &str) -> BTreeSet<&str> {
    source
        .lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once('='))
        .map(|(id, _)| id.trim())
        .collect()
}

/// Codes of `codes` without a key in `source`.
fn missing<'c>(codes: &[&'c str], source: &str) -> Vec<&'c str> {
    let ids = ids(source);
    codes
        .iter()
        .copied()
        .filter(|code| !ids.contains(code.replace('.', "-").as_str()))
        .collect()
}

#[test]
fn every_error_code_has_a_key_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let missing = missing(ERROR_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

#[test]
fn every_warning_code_has_a_key_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let missing = missing(WARNING_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

#[test]
fn a_warning_key_removed_from_vi_is_reported_by_code() {
    let vi: String = errors_ftl("vi")
        .lines()
        .filter(|line| !line.starts_with("request-path_param_empty"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(missing(WARNING_CODES, &vi), ["request.path_param_empty"]);
}

/// Error codes added in M3 (D19).
const M3_ERROR_CODES: &[&str] = &[
    "template.prompt_required",
    "template.strict",
    "template.chain_ambiguous",
    "template.chain_cycle",
    "template.chain_failed",
    "env.not_found",
    "env.ambiguous",
    "env.duplicate_name",
    "env.invalid_name",
    "vars.stale_revision",
    "vars.env_file_invalid",
];

/// Warning codes added in M3 (D19).
const M3_WARNING_CODES: &[&str] = &[
    "template.undefined",
    "template.unknown_dynamic",
    "template.recursion",
    "template.chain_unknown",
    "template.chain_no_response",
    "template.chain_no_match",
    "template.chain_multiple",
    "template.chain_not_json",
    "template.invalid_response",
    "vars.env_line_invalid",
    "vars.env_file_unreadable",
];

#[test]
fn ac18_b_m3_error_codes_are_listed_and_have_en_and_vi_keys() {
    let absent: Vec<&str> = M3_ERROR_CODES
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .collect();
    assert!(absent.is_empty(), "ERROR_CODES lacks {absent:?}");
    for lang in ["en", "vi"] {
        let missing = missing(M3_ERROR_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

#[test]
fn ac18_b_m3_warning_codes_are_listed_and_have_en_and_vi_keys() {
    let absent: Vec<&str> = M3_WARNING_CODES
        .iter()
        .copied()
        .filter(|code| !WARNING_CODES.contains(code))
        .collect();
    assert!(absent.is_empty(), "WARNING_CODES lacks {absent:?}");
    for lang in ["en", "vi"] {
        let missing = missing(M3_WARNING_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

/// Error and warning codes added in M3B: exactly the AC-22.d code set from the
/// T2 contract, including `cookies.invalid_file` (CLI cookie jar file, T14).
const M3B_CODES: &[&str] = &[
    "secret.store_unavailable",
    "secret.locked",
    "secret.bad_passphrase",
    "secret.backend",
    "secret.not_secret",
    "secret.name_taken",
    "secret.span_invalid",
    "secret.plaintext",
    "vars.secret_unavailable",
    "vars.secret_in_file",
    "auth.header_overridden",
    "auth.oauth2_login_required",
    "auth.oauth2_token_failed",
    "auth.oauth2_state_mismatch",
    "auth.oauth2_timeout",
    "auth.oauth2_callback_unsupported",
    "auth.oauth2_denied",
    "auth.oauth2_expired",
    "auth.flow_unknown",
    "auth.digest_challenge_invalid",
    "auth.jwt_key_invalid",
    "auth.jwt_claims_invalid",
    "auth.sigv4_invalid",
    "auth.oauth1_invalid",
    "cookies.stale_revision",
    "cookies.invalid_file",
    "http.pac",
    "http.proxy_auth",
];

#[test]
fn ac22_d_m3b_codes_are_listed_and_have_en_and_vi_keys() {
    let absent: Vec<&str> = M3B_CODES
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code) && !WARNING_CODES.contains(code))
        .collect();
    assert!(
        absent.is_empty(),
        "ERROR_CODES/WARNING_CODES lack {absent:?}"
    );
    for lang in ["en", "vi"] {
        let missing = missing(M3B_CODES, &errors_ftl(lang));
        assert!(
            missing.is_empty(),
            "{lang}/errors.ftl lacks keys for {missing:?}"
        );
    }
}

#[test]
fn ac22_d_a_key_removed_from_vi_is_reported_by_code() {
    let vi: String = errors_ftl("vi")
        .lines()
        .filter(|line| !line.starts_with("auth-oauth2_login_required"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(missing(M3B_CODES, &vi), ["auth.oauth2_login_required"]);
}

/// Error codes added with history and the movable data folder.
const M4B_ERROR_CODES: &[&str] = &[
    "history.unavailable",
    "history.too_new",
    "history.io",
    "history.not_found",
    "history.parent_missing",
    "response.history_missing",
    "settings.invalid_history_limit",
    "settings.invalid_data_dir",
    "settings.data_dir_unsaved",
];

/// Warning codes added with history and the movable data folder.
const M4B_WARNING_CODES: &[&str] = &[
    "history.write_failed",
    "history.masked_fields",
    "settings.data_dir_copy_failed",
    "settings.data_dir_cleanup_failed",
    "settings.data_dir_unavailable",
];

#[test]
fn ac20_a_m4b_codes_are_listed_and_have_en_and_vi_keys() {
    let absent: Vec<&str> = M4B_ERROR_CODES
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .chain(
            M4B_WARNING_CODES
                .iter()
                .copied()
                .filter(|code| !WARNING_CODES.contains(code)),
        )
        .collect();
    assert!(
        absent.is_empty(),
        "ERROR_CODES/WARNING_CODES lack {absent:?}"
    );
    for lang in ["en", "vi"] {
        let source = errors_ftl(lang);
        let mut gaps = missing(M4B_ERROR_CODES, &source);
        gaps.extend(missing(M4B_WARNING_CODES, &source));
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
    }
}

#[test]
fn ac20_c_an_m4b_key_removed_from_vi_is_reported_by_code() {
    let vi: String = errors_ftl("vi")
        .lines()
        .filter(|line| !line.starts_with("history-not_found"))
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(missing(M4B_ERROR_CODES, &vi), ["history.not_found"]);
    assert_eq!(missing(ERROR_CODES, &vi), ["history.not_found"]);
}

/// Every `AuthError`, each carrying a distinctive detail where it has one.
fn auth_errors() -> Vec<sendrook_auth::AuthError> {
    use sendrook_auth::AuthError as A;
    vec![
        A::DigestChallengeInvalid("detail-digest".into()),
        A::JwtKeyInvalid("detail-jwt-key".into()),
        A::JwtClaimsInvalid("detail-jwt-claims".into()),
        A::Sigv4Invalid("detail-sigv4".into()),
        A::Oauth1Invalid("detail-oauth1".into()),
        A::Oauth2StateMismatch,
        A::Unsupported,
    ]
}

#[test]
fn auth_errors_render_their_detail_from_the_http_and_engine_paths() {
    for lang in ["en", "vi"] {
        let tr = sendrook_engine::i18n::Translator::new(lang);
        for e in auth_errors() {
            let detail = e.args().into_iter().map(|(_, v)| v).next();
            let http = sendrook_http::HttpError::Auth(e.clone());
            let engine = sendrook_engine::EngineError::Auth(e.clone());
            for (path, text) in [
                ("http", tr.error(http.code(), &http.args())),
                ("engine", tr.error(engine.code(), &engine.args())),
            ] {
                assert!(
                    !text.contains('{') && !text.contains('}'),
                    "{lang} {path} {}: unfilled placeholder in {text:?}",
                    e.code()
                );
                assert!(
                    !text.contains(&e.to_string()),
                    "{lang} {path} {}: English error text leaked into {text:?}",
                    e.code()
                );
                if let Some(detail) = &detail {
                    assert!(
                        text.contains(detail.as_str()),
                        "{lang} {path} {}: {text:?} lacks {detail:?}",
                        e.code()
                    );
                }
            }
        }
    }
}

/// Every `kind` the plaintext-secret scanner reports.
const LEAK_KINDS: &[&str] = &[
    "aws_access_key",
    "jwt",
    "github_token",
    "slack_token",
    "stripe_key",
    "google_api_key",
    "private_key",
    "bearer",
    "sensitive_query",
    "sensitive_header",
    "auth_field",
];

#[test]
fn plaintext_warning_names_each_kind_in_words_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let tr = sendrook_engine::i18n::Translator::new(lang);
        for kind in LEAK_KINDS {
            let args = [("kind".to_owned(), (*kind).to_owned())].into();
            let text = tr.error("secret.plaintext", &args);
            assert!(
                !text.contains('_') && !text.contains('{'),
                "{lang} {kind}: raw id or placeholder in {text:?}"
            );
            assert_ne!(text, "secret.plaintext", "{lang}: key missing");
        }
    }
    let vi = sendrook_engine::i18n::Translator::new("vi");
    let args = [("kind".to_owned(), "jwt".to_owned())].into();
    assert!(vi.error("secret.plaintext", &args).contains("văn bản thô"));
}

// ---- AC-24.a: codes for scripts and workspace trust ----

/// Codes added for scripts and workspace trust (errors and warnings; some are both).
const M5A_CODES: &[&str] = &[
    "script.error",
    "script.timeout",
    "script.memory",
    "script.cancelled",
    "script.no_environment",
    "script.skipped_untrusted",
    "script.body_truncated",
    "script.logs_truncated",
    "workspace.trust_required",
    "workspace.script_kept",
];

#[test]
fn ac24_a_m5a_codes_are_listed_and_have_en_and_vi_keys() {
    let absent: Vec<&str> = M5A_CODES
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code) && !WARNING_CODES.contains(code))
        .collect();
    assert!(
        absent.is_empty(),
        "ERROR_CODES/WARNING_CODES lack {absent:?}"
    );
    for lang in ["en", "vi"] {
        let gaps = missing(M5A_CODES, &errors_ftl(lang));
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
    }
}

// ---- AC-21.a: codes of the collection runner ----

/// Error codes added for the collection runner and its data files.
const RUN_CODES: &[&str] = &[
    "run.data_unsupported",
    "run.data_io",
    "run.data_invalid",
    "run.data_empty",
    "run.folder_not_found",
    "run.request_not_in_target",
    "run.not_a_target",
    "run.iterations_invalid",
];

#[test]
fn ac21_a_run_codes_are_listed_and_have_en_and_vi_keys() {
    let absent: Vec<&str> = RUN_CODES
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .collect();
    assert!(absent.is_empty(), "ERROR_CODES lacks {absent:?}");
    for lang in ["en", "vi"] {
        let source = errors_ftl(lang);
        let gaps = missing(RUN_CODES, &source);
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
        let dashed: Vec<&str> = source
            .lines()
            .filter(|line| line.starts_with("run-") && line.contains('—'))
            .collect();
        assert!(
            dashed.is_empty(),
            "{lang}/errors.ftl has em dash: {dashed:?}"
        );
    }
}

#[test]
fn ac21_a_run_errors_have_their_code_and_every_field_as_args() {
    use sendrook_engine::EngineError as E;
    /// An error, its code and its expected `(arg, value)` pairs.
    type Case = (E, &'static str, Vec<(&'static str, &'static str)>);
    let id: sendrook_model::Id = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let cases: Vec<Case> = vec![
        (
            E::RunDataUnsupported {
                path: "data.txt".into(),
                extension: "txt".into(),
            },
            "run.data_unsupported",
            vec![("path", "data.txt"), ("extension", "txt")],
        ),
        (
            E::RunDataIo {
                path: "data.csv".into(),
                message: "not found".into(),
            },
            "run.data_io",
            vec![("path", "data.csv"), ("message", "not found")],
        ),
        (
            E::RunDataInvalid {
                path: "data.json".into(),
                line: 3,
                column: Some(7),
                message: "expected value".into(),
            },
            "run.data_invalid",
            vec![
                ("path", "data.json"),
                ("line", "3"),
                ("column", "7"),
                ("message", "expected value"),
            ],
        ),
        (
            E::RunDataEmpty {
                path: "data.csv".into(),
            },
            "run.data_empty",
            vec![("path", "data.csv")],
        ),
        (
            E::RunFolderNotFound {
                name: "Users".into(),
            },
            "run.folder_not_found",
            vec![("name", "Users")],
        ),
        (
            E::RunRequestNotInTarget { id },
            "run.request_not_in_target",
            vec![("id", "01ARZ3NDEKTSV4RRFFQ69G5FAV")],
        ),
        (
            E::RunNotATarget {
                path: "/tmp/nothing".into(),
            },
            "run.not_a_target",
            vec![("path", "/tmp/nothing")],
        ),
        (
            E::RunIterationsInvalid { value: 0 },
            "run.iterations_invalid",
            vec![("value", "0")],
        ),
    ];
    for (error, code, expected) in cases {
        assert_eq!(error.code(), code);
        let args = error.args();
        assert_eq!(args.len(), expected.len(), "{code}: {args:?}");
        for (key, value) in expected {
            assert_eq!(
                args.get(key).map(String::as_str),
                Some(value),
                "{code} {key}: {args:?}"
            );
        }
    }
}

#[test]
fn ac21_a_data_invalid_without_column_has_no_column_arg() {
    let error = sendrook_engine::EngineError::RunDataInvalid {
        path: "data.csv".into(),
        line: 2,
        column: None,
        message: "unterminated quote".into(),
    };
    let args = error.args();
    assert!(!args.contains_key("column"), "{args:?}");
    assert_eq!(args.get("line").map(String::as_str), Some("2"));
}

#[test]
fn ac24_a_trust_required_error_code_and_args() {
    use sendrook_model::{ScriptCensus, TrustOrigin};
    let e = sendrook_engine::EngineError::TrustRequired {
        census: ScriptCensus {
            total: 3,
            collection: true,
            folders: 1,
            requests: 1,
            commands: 0,
        },
        origin: TrustOrigin::Git,
        name: "team-api".into(),
    };
    assert_eq!(e.code(), "workspace.trust_required");
    let args = e.args();
    for (key, value) in [
        ("total", "3"),
        ("collection", "true"),
        ("folders", "1"),
        ("requests", "1"),
        ("origin", "git"),
        ("name", "team-api"),
    ] {
        assert_eq!(
            args.get(key).map(String::as_str),
            Some(value),
            "{key}: {args:?}"
        );
    }
}

#[test]
fn ac24_a_script_error_keeps_the_script_code() {
    for code in [
        "script.error",
        "script.timeout",
        "script.memory",
        "script.cancelled",
    ] {
        let e = sendrook_engine::EngineError::Script {
            error: sendrook_script::ScriptError {
                code,
                owner: "Team API / Users / Get".into(),
                line: Some(4),
                message: "boom".into(),
            },
            phase: sendrook_script::Phase::PreRequest,
            limits: sendrook_script::Limits::default(),
        };
        assert_eq!(e.code(), code);
        let args = e.args();
        for (key, value) in [
            ("location", "Team API / Users / Get"),
            ("line", "4"),
            ("message", "boom"),
        ] {
            assert_eq!(
                args.get(key).map(String::as_str),
                Some(value),
                "{code} {key}: {args:?}"
            );
        }
    }
}

// ---- AC-01.e: source control codes ----

/// Source control error codes, their arguments and the exact English sentence.
const GIT_ERROR_CODES: &[(&str, &[&str], &str)] = &[
    (
        "git.not_installed",
        &[],
        "Git is not installed. Install Git to use source control.",
    ),
    (
        "git.not_a_repo",
        &[],
        "This workspace is not in a Git repository.",
    ),
    (
        "git.command_failed",
        &["step", "message"],
        "Git { $step } failed: { $message }",
    ),
    (
        "git.auth_failed",
        &["message"],
        "Git could not sign in to the remote: { $message }",
    ),
    (
        "git.no_upstream",
        &["branch"],
        "Branch { $branch } has no upstream branch.",
    ),
    ("git.nothing_to_commit", &[], "Nothing is staged to commit."),
    ("git.empty_message", &[], "Write a commit message first."),
    (
        "git.identity_missing",
        &[],
        "Git does not know who you are. Set user.name and user.email in Git first.",
    ),
    ("git.cancelled", &[], "The Git operation was cancelled."),
    (
        "git.read_failed",
        &["message"],
        "Could not read the Git repository: { $message }",
    ),
    (
        "git.not_conflicted",
        &["path"],
        "{ $path } has no merge conflict.",
    ),
    (
        "git.resolve_incomplete",
        &["missing"],
        "Choose a side for every field first ({ $missing } left).",
    ),
];

const GIT_WARNING: (&str, &[&str], &str) = (
    "workspace.git_conflict",
    &["path"],
    "{ $path } has Git conflict markers. Showing your side until the conflict is resolved.",
);

/// The value of the `code` message in `source`, trimmed.
fn sentence<'s>(source: &'s str, code: &str) -> &'s str {
    message(source, code)
        .split_once('=')
        .map(|(_, value)| value.trim())
        .unwrap_or_default()
}

#[test]
fn ac01_e_m10_codes_args_and_sentences() {
    use sendrook_engine::EngineError as E;
    let errors = [
        (E::GitNotInstalled, vec![]),
        (E::GitNotARepo, vec![]),
        (
            E::GitCommandFailed {
                step: "init".into(),
                message: "already a repository".into(),
            },
            vec![("step", "init"), ("message", "already a repository")],
        ),
        (
            E::GitAuthFailed {
                message: "Authentication failed".into(),
            },
            vec![("message", "Authentication failed")],
        ),
        (
            E::GitNoUpstream {
                branch: "feature".into(),
            },
            vec![("branch", "feature")],
        ),
        (E::GitNothingToCommit, vec![]),
        (E::GitEmptyMessage, vec![]),
        (E::GitIdentityMissing, vec![]),
        (E::GitCancelled, vec![]),
        (
            E::GitReadFailed {
                message: "bad object".into(),
            },
            vec![("message", "bad object")],
        ),
        (
            E::GitNotConflicted {
                path: "orders/create.req.yaml".into(),
            },
            vec![("path", "orders/create.req.yaml")],
        ),
        (
            E::GitResolveIncomplete { missing: 2 },
            vec![("missing", "2")],
        ),
    ];
    assert_eq!(errors.len(), GIT_ERROR_CODES.len());
    for ((error, expected), (code, names, _)) in errors.iter().zip(GIT_ERROR_CODES) {
        assert_eq!(error.code(), *code);
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
        let args = error.args();
        assert_eq!(args.len(), names.len(), "{code}: {args:?}");
        for (name, (key, value)) in names.iter().zip(expected) {
            assert_eq!(name, key, "{code}");
            assert_eq!(
                args.get(*key).map(String::as_str),
                Some(*value),
                "{code} {key}: {args:?}"
            );
        }
    }
    assert!(
        WARNING_CODES.contains(&GIT_WARNING.0),
        "WARNING_CODES lacks {}",
        GIT_WARNING.0
    );
    assert!(!ERROR_CODES.contains(&GIT_WARNING.0));

    let en = errors_ftl("en");
    let vi = errors_ftl("vi");
    for (code, names, english) in GIT_ERROR_CODES.iter().chain([&GIT_WARNING]) {
        assert_eq!(sentence(&en, code), *english, "en {code}");
        let local = sentence(&vi, code);
        assert!(!local.is_empty(), "vi {code} is empty");
        assert_ne!(local, *english, "vi {code} is the English sentence");
        for (lang, line) in [("en", sentence(&en, code)), ("vi", local)] {
            assert!(!line.contains('—'), "{lang} {code} has em dash: {line}");
            for name in *names {
                assert!(
                    line.contains(&format!("${name}")),
                    "{lang} {code} does not use ${name}: {line}"
                );
            }
        }
    }
}

// ---- AC-01.e: colour theme and template codes ----

/// Colour theme and template error codes, their arguments and the exact English sentence.
const THEME_TEMPLATE_ERROR_CODES: &[(&str, &[&str], &str)] = &[
    (
        "color_theme.syntax",
        &["line", "column"],
        "The theme file is not valid JSON (line { $line }, column { $column }).",
    ),
    (
        "color_theme.schema_unsupported",
        &["schema"],
        "This theme file uses an unsupported format: { $schema }.",
    ),
    (
        "color_theme.name_missing",
        &[],
        "The theme file has no name.",
    ),
    (
        "color_theme.no_variant",
        &[],
        "The theme file has neither a light nor a dark version.",
    ),
    (
        "color_theme.too_large",
        &["bytes", "max"],
        "The theme file is too large ({ $bytes } bytes, at most { $max }).",
    ),
    (
        "color_theme.not_found",
        &["id"],
        "Theme { $id } is not installed.",
    ),
    (
        "color_theme.builtin_readonly",
        &["id"],
        "Built-in themes cannot be removed.",
    ),
    (
        "color_theme.no_store",
        &[],
        "Themes cannot be installed: there is no settings folder.",
    ),
    (
        "request_template.not_found",
        &["path"],
        "Template { $path } does not exist.",
    ),
    (
        "request_template.path_invalid",
        &["path"],
        "{ $path } is not a template file in this workspace.",
    ),
    (
        "request_template.exists",
        &["name"],
        "A template named “{ $name }” already exists.",
    ),
    (
        "request_template.name_invalid",
        &["name"],
        "“{ $name }” cannot be used as a template name.",
    ),
    (
        "request_template.snippet_empty",
        &["name"],
        "Snippet “{ $name }” has no headers and no body.",
    ),
    (
        "request_template.not_request",
        &["path"],
        "{ $path } is a snippet, not a request template.",
    ),
    (
        "request_template.no_headers",
        &["path"],
        "Snippet { $path } has no headers to insert.",
    ),
    (
        "request_template.parse",
        &["path"],
        "Template { $path } could not be read.",
    ),
];

/// Colour theme and template warning codes, their arguments and the exact English sentence.
const THEME_TEMPLATE_WARNING_CODES: &[(&str, &[&str], &str)] = &[
    (
        "color_theme.unknown_key",
        &["variant", "key"],
        "Unknown colour “{ $key }” in the { $variant } version was ignored.",
    ),
    (
        "color_theme.invalid_color",
        &["variant", "key", "value"],
        "Colour “{ $key }” in the { $variant } version is not valid ({ $value }) and was ignored.",
    ),
    (
        "color_theme.invalid_font",
        &["variant", "key"],
        "Font “{ $key }” in the { $variant } version is not valid and was ignored.",
    ),
    (
        "color_theme.low_contrast",
        &["variant", "pair", "ratio"],
        "Text may be hard to read in the { $variant } version ({ $pair }, contrast { $ratio }:1).",
    ),
    (
        "color_theme.missing",
        &["id"],
        "The chosen theme { $id } is missing or invalid; Sendrook Default is used.",
    ),
    (
        "color_theme.file_skipped",
        &["file"],
        "Theme file { $file } could not be read and was skipped.",
    ),
    (
        "request_template.parse",
        &["path"],
        "Template { $path } could not be read.",
    ),
    (
        "request_template.credential_dropped",
        &["location"],
        "The value of { $location } was left out of the template.",
    ),
];

#[test]
fn ac01_e_m11a_codes_args_and_sentences() {
    use sendrook_engine::EngineError as E;
    use sendrook_workspace::WorkspaceError as W;
    let template = "templates/paginated-get.req.yaml";
    let workspace = [
        (
            W::TemplateNotFound {
                path: template.into(),
            },
            vec![("path", template)],
        ),
        (
            W::TemplatePathInvalid {
                path: "orders/create.req.yaml".into(),
            },
            vec![("path", "orders/create.req.yaml")],
        ),
        (
            W::TemplateExists {
                name: "Paginated GET".into(),
            },
            vec![("name", "Paginated GET")],
        ),
        (
            W::TemplateNameInvalid { name: "..".into() },
            vec![("name", "..")],
        ),
        (
            W::TemplateSnippetEmpty {
                name: "Empty".into(),
            },
            vec![("name", "Empty")],
        ),
        (
            W::TemplateParse {
                path: template.into(),
            },
            vec![("path", template)],
        ),
    ];
    let mut errors = vec![
        (
            E::ColorThemeSyntax {
                line: 3,
                column: 14,
            },
            vec![("line", "3"), ("column", "14")],
        ),
        (
            E::ColorThemeSchemaUnsupported {
                schema: "sendrook.theme/9".into(),
            },
            vec![("schema", "sendrook.theme/9")],
        ),
        (E::ColorThemeNameMissing, vec![]),
        (E::ColorThemeNoVariant, vec![]),
        (
            E::ColorThemeTooLarge {
                bytes: 70_000,
                max: 65_536,
            },
            vec![("bytes", "70000"), ("max", "65536")],
        ),
        (
            E::ColorThemeNotFound {
                id: "file:frost".into(),
            },
            vec![("id", "file:frost")],
        ),
        (
            E::ColorThemeBuiltinReadonly {
                id: "builtin:nord".into(),
            },
            vec![("id", "builtin:nord")],
        ),
        (E::ColorThemeNoStore, vec![]),
        (
            E::TemplateNotRequest {
                path: "templates/auth.snippet.yaml".into(),
            },
            vec![("path", "templates/auth.snippet.yaml")],
        ),
        (
            E::TemplateNoHeaders {
                path: "templates/body.snippet.yaml".into(),
            },
            vec![("path", "templates/body.snippet.yaml")],
        ),
    ];
    for (error, expected) in workspace {
        // The workspace error answers the same code and args on its own and inside the engine error.
        let code = error.code();
        let args = error.args();
        let wrapped = E::from(error);
        assert_eq!(wrapped.code(), code);
        assert_eq!(wrapped.args(), args);
        errors.push((wrapped, expected));
    }

    let stated = |code: &str| {
        THEME_TEMPLATE_ERROR_CODES
            .iter()
            .find(|(c, _, _)| *c == code)
            .map(|(_, names, _)| *names)
    };
    let mut seen = BTreeSet::new();
    for (error, expected) in &errors {
        let code = error.code();
        let names = stated(code).unwrap_or_else(|| panic!("unexpected code {code}"));
        assert!(seen.insert(code), "{code} returned twice");
        let args = error.args();
        assert_eq!(
            args.keys().map(String::as_str).collect::<BTreeSet<_>>(),
            names.iter().copied().collect::<BTreeSet<_>>(),
            "{code} args"
        );
        for (key, value) in expected {
            assert_eq!(
                args.get(*key).map(String::as_str),
                Some(*value),
                "{code} {key}: {args:?}"
            );
        }
    }
    assert_eq!(seen.len(), THEME_TEMPLATE_ERROR_CODES.len());

    for (code, _, _) in THEME_TEMPLATE_ERROR_CODES {
        assert!(ERROR_CODES.contains(code), "ERROR_CODES lacks {code}");
    }
    for (code, _, _) in THEME_TEMPLATE_WARNING_CODES {
        assert!(WARNING_CODES.contains(code), "WARNING_CODES lacks {code}");
    }

    let en = errors_ftl("en");
    let vi = errors_ftl("vi");
    for (code, names, english) in THEME_TEMPLATE_ERROR_CODES
        .iter()
        .chain(THEME_TEMPLATE_WARNING_CODES)
    {
        let line = sentence(&en, code);
        assert_eq!(line, *english, "en {code}");
        let used: BTreeSet<&str> = names
            .iter()
            .copied()
            .filter(|name| !SENTENCE_UNUSED_ARGS.contains(&(*code, *name)))
            .collect();
        assert_eq!(variables(line), used, "en {code} variables");
        let local = sentence(&vi, code);
        assert!(!local.is_empty(), "vi {code} is empty");
        assert_ne!(local, *english, "vi {code} is the English sentence");
        assert!(!local.contains('—'), "vi {code} has em dash: {local}");
        assert_eq!(variables(local), used, "vi {code} variables");
    }
}

/// The codes returned by `Error::code()` in `crates/proto-mqtt/src/error.rs`. The error
/// type is crate-private, so the codes are read from the arms of that function.
fn proto_mqtt_error_codes() -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../proto-mqtt/src/error.rs");
    let src = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let start = src
        .find("fn code(&self)")
        .unwrap_or_else(|| panic!("{} has no fn code(&self)", path.display()));
    let body = &src[start..];
    let body = &body[..body.find("\n    }\n").expect("end of fn code")];
    let arms = body.matches("=>").count();
    let codes: Vec<String> = regex::Regex::new(r#"=>\s*"([a-z_]+\.[a-z_]+)""#)
        .unwrap()
        .captures_iter(body)
        .map(|c| c[1].to_owned())
        .collect();
    assert_eq!(
        codes.len(),
        arms,
        "every arm of fn code returns a literal code"
    );
    codes
}

#[test]
fn proto_mqtt_error_codes_are_listed_and_have_en_and_vi_keys() {
    let codes = proto_mqtt_error_codes();
    assert!(
        codes.iter().any(|c| c == "mqtt.connect_refused"),
        "the scan must read the MQTT codes: {codes:?}"
    );
    let codes: Vec<&str> = codes.iter().map(String::as_str).collect();
    let absent: Vec<&str> = codes
        .iter()
        .copied()
        .filter(|code| !ERROR_CODES.contains(code))
        .collect();
    assert!(absent.is_empty(), "ERROR_CODES lacks {absent:?}");
    for lang in ["en", "vi"] {
        let gaps = missing(&codes, &errors_ftl(lang));
        assert!(gaps.is_empty(), "{lang}/errors.ftl lacks keys for {gaps:?}");
    }
}

#[path = "i18n_codes/m11b.rs"]
mod m11b;

#[path = "i18n_codes/m12a.rs"]
mod m12a;

#[path = "i18n_codes/m12b.rs"]
mod m12b;

#[path = "i18n_codes/m12c.rs"]
mod m12c;

#[path = "i18n_codes/m13.rs"]
mod m13;

/// Stated args that the contract's English sentence does not show.
const SENTENCE_UNUSED_ARGS: &[(&str, &str)] = &[("color_theme.builtin_readonly", "id")];

/// The `$name` variables of a Fluent message value.
fn variables(line: &str) -> BTreeSet<&str> {
    line.split('$')
        .skip(1)
        .map(|rest| {
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .collect()
}
