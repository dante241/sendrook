//! M3B storage: secret variable rows (`secret: true`, `value: ""` on disk at every
//! scope, `vars.secret_in_file`), every `Auth` variant in request/folder/collection
//! files, and the lazy format version 4.

use crate::common;
#[path = "secrets_auth/plugin_auth.rs"]
mod plugin_auth;

use std::fs;
use std::path::{Path, PathBuf};

use common::{changed, collection, folder, request, snapshot};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, DigestAlgorithm,
    DigestAuth, Environment, Extra, Id, Item, JwtAlgorithm, JwtAuth, OAuth1Auth, OAuth1Method,
    OAuth1Placement, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, Variable,
};
use sendrook_workspace::{Opened, WorkspaceError, create, open, read_request_file, save};

const SECRET: &str = "s3cr3t";
/// Hand-edited file value; non-hex so it cannot occur inside random ids.
const HAND: &str = "zz-s3cr3t-zz";

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn secret(key: &str, value: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, value)
    }
}

fn env(name: &str, variables: Vec<Variable>) -> Environment {
    Environment {
        id: Id::new(),
        name: name.into(),
        color: None,
        variables,
        extra: Extra::new(),
    }
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn manifest(dir: &Path) -> PathBuf {
    dir.join("sendrook.yaml")
}

fn col_dir(dir: &Path) -> PathBuf {
    dir.join("collections").join("api")
}

fn folder_dir(dir: &Path) -> PathBuf {
    col_dir(dir).join("auth")
}

fn req_file(dir: &Path) -> PathBuf {
    folder_dir(dir).join("login.req.yaml")
}

fn env_file(dir: &Path) -> PathBuf {
    dir.join("environments").join("dev.env.yaml")
}

/// Workspace `Demo` → collection `API` → folder `Auth` → request `Login`.
fn demo(dir: &Path) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    o.workspace.collections.push(collection(
        "API",
        vec![Item::Folder(folder(
            "Auth",
            vec![Item::Request(request("Login"))],
        ))],
    ));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

fn coll(o: &mut Opened) -> &mut sendrook_model::Collection {
    &mut o.workspace.collections[0]
}

fn fold(o: &mut Opened) -> &mut sendrook_model::Folder {
    match &mut o.workspace.collections[0].items[0] {
        Item::Folder(f) => f,
        Item::Request(_) => panic!("expected folder"),
    }
}

fn req(o: &mut Opened) -> &mut sendrook_model::Request {
    match &mut fold(o).items[0] {
        Item::Request(r) => r,
        Item::Folder(_) => panic!("expected request"),
    }
}

fn format_version(dir: &Path) -> u32 {
    open(dir).unwrap().workspace.format_version
}

/// Every file under `dir` (including `.sendrook/`) whose bytes contain `needle`.
fn files_containing(dir: &Path, needle: &str) -> Vec<PathBuf> {
    fn walk(d: &Path, needle: &[u8], out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, needle, out);
            } else if fs::read(&path)
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle)
            {
                out.push(path);
            }
        }
    }
    let mut out = vec![];
    walk(dir, needle.as_bytes(), &mut out);
    out
}

// ---------------------------------------------------------------- AC-01 secrets

/// AC-01.a: secret rows at every scope (global, collection, folder, environment)
/// with a value set in the model → files hold `secret: true` + `value: ""`, the
/// value is in no file under the root.
#[test]
fn ac01_a_secret_rows_written_with_empty_value_at_every_scope() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    o.workspace.variables.push(secret("g_token", SECRET));
    coll(&mut o).variables.push(secret("c_token", SECRET));
    fold(&mut o).variables.push(secret("f_token", SECRET));
    o.workspace
        .environments
        .push(env("Dev", vec![secret("token", SECRET), var("host", "h")]));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    assert_eq!(
        files_containing(dir.path(), SECRET),
        Vec::<PathBuf>::new(),
        "secret value must not be in any workspace file"
    );
    for path in [
        manifest(dir.path()),
        col_dir(dir.path()).join("_collection.yaml"),
        folder_dir(dir.path()).join("_folder.yaml"),
        env_file(dir.path()),
    ] {
        let t = text(&path);
        assert!(t.contains("secret: true"), "{}:\n{t}", path.display());
        assert!(t.contains("value: \"\""), "{}:\n{t}", path.display());
    }
    let dev = text(&env_file(dir.path()));
    assert!(
        dev.contains("- key: token\n  value: \"\"\n  secret: true\n"),
        "{dev}"
    );
    // The non-secret row keeps its value.
    assert!(dev.contains("- key: host\n  value: h\n"), "{dev}");

    // Reading back: secret rows are flagged with an empty value, no warning.
    let back = open(dir.path()).unwrap();
    assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    let token = &back.workspace.environments[0].variables[0];
    assert!(token.secret);
    assert_eq!(token.value, "");
    assert_eq!(back.workspace.variables[0].value, "");
    assert!(back.workspace.variables[0].secret);
}

/// AC-01.c: a v3 workspace without secrets or auth stays at 3; adding one
/// secret row at any scope raises it to 4; it never goes down.
#[test]
fn ac01_c_secret_raises_format_to_4_lazily_and_never_lowers() {
    type Add = fn(&mut Opened);
    let scopes: [(&str, Add); 4] = [
        ("global", |o| o.workspace.variables.push(secret("s", ""))),
        ("collection", |o| coll(o).variables.push(secret("s", ""))),
        ("folder", |o| fold(o).variables.push(secret("s", ""))),
        ("environment", |o| {
            o.workspace.environments[0].variables.push(secret("s", ""))
        }),
    ];
    for (scope, add) in scopes {
        let dir = tempfile::tempdir().unwrap();
        let mut o = demo(dir.path());
        o.workspace.variables.push(var("plain", "1"));
        o.workspace
            .environments
            .push(env("Dev", vec![var("host", "h")]));
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(format_version(dir.path()), 3, "{scope}: v3 baseline");

        // Load → save without secrets stays at 3, byte-identical.
        let before = snapshot(dir.path());
        let mut o = open(dir.path()).unwrap();
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(
            changed(&before, &snapshot(dir.path())),
            Vec::<String>::new()
        );
        assert!(
            text(&manifest(dir.path())).contains("format_version: 3\n"),
            "{scope}"
        );

        add(&mut o);
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert!(
            text(&manifest(dir.path())).contains("format_version: 4\n"),
            "{scope}: secret row must raise format_version to 4:\n{}",
            text(&manifest(dir.path()))
        );

        // Removing the secret again never lowers the version.
        let mut o = open(dir.path()).unwrap();
        o.workspace.variables.retain(|v| !v.secret);
        coll(&mut o).variables.clear();
        fold(&mut o).variables.clear();
        for e in &mut o.workspace.environments {
            e.variables.retain(|v| !v.secret);
        }
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
        assert_eq!(format_version(dir.path()), 4, "{scope}: never lowers");
    }
}

/// AC-01.d: manifest newer than `CURRENT_FORMAT_VERSION` → opened read-only, never overwritten.
#[test]
fn ac01_d_newer_format_opens_read_only_and_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    demo(dir.path());
    let m = manifest(dir.path());
    let raised = text(&m).replace(
        "format_version: 1\n",
        &format!(
            "format_version: {}\n",
            sendrook_model::CURRENT_FORMAT_VERSION + 1
        ),
    );
    assert!(
        raised.contains(&format!(
            "format_version: {}\n",
            sendrook_model::CURRENT_FORMAT_VERSION + 1
        )),
        "{raised}"
    );
    fs::write(&m, &raised).unwrap();
    let before = snapshot(dir.path());

    let mut o = open(dir.path()).unwrap();
    assert!(o.read_only);
    assert_eq!(
        o.workspace.format_version,
        sendrook_model::CURRENT_FORMAT_VERSION + 1
    );
    o.workspace.variables.push(secret("s", ""));
    assert!(save(&o.workspace, dir.path(), &mut o.file_index).is_err());
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

/// AC-01.e: a hand-edited secret row with a value → `vars.secret_in_file
/// {name, path}` on open, the value is dropped, the next save writes `value: ""`.
#[test]
fn ac01_e_hand_edited_secret_value_warns_is_ignored_and_cleared_on_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    let dev = env("Dev", vec![]);
    let dev_id = dev.id;
    o.workspace.environments.push(dev);
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    fs::write(
        env_file(dir.path()),
        format!(
            "id: {dev_id}\nname: Dev\nvariables:\n- key: token\n  value: {HAND}\n  secret: true\n- key: host\n  value: h\n"
        ),
    )
    .unwrap();

    let mut o = open(dir.path()).unwrap();
    let hits: Vec<_> = o
        .warnings
        .iter()
        .filter(|w| w.code == "vars.secret_in_file")
        .collect();
    assert_eq!(hits.len(), 1, "{:?}", o.warnings);
    assert_eq!(
        hits[0].args.get("name").map(String::as_str),
        Some("token"),
        "{:?}",
        hits[0]
    );
    let path = hits[0].args.get("path").cloned().unwrap_or_default();
    assert!(path.ends_with("dev.env.yaml"), "path arg: {path:?}");
    assert!(!hits[0].message.contains(HAND), "{:?}", hits[0]);

    let vars = &o.workspace.environments[0].variables;
    assert!(vars[0].secret);
    assert_eq!(vars[0].value, "", "file value of a secret row is ignored");
    assert_eq!(vars[1].value, "h", "non-secret row keeps its value");

    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let t = text(&env_file(dir.path()));
    assert!(
        t.contains("- key: token\n  value: \"\"\n  secret: true\n"),
        "{t}"
    );
    assert_eq!(files_containing(dir.path(), HAND), Vec::<PathBuf>::new());
    assert!(open(dir.path()).unwrap().warnings.is_empty());
}

/// AC-01.e at a container scope: same warning from `_folder.yaml`.
#[test]
fn ac01_e_hand_edited_secret_in_folder_meta_warns() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    fold(&mut o).variables.push(secret("f_token", ""));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let meta = folder_dir(dir.path()).join("_folder.yaml");
    let t = text(&meta);
    let edited = t.replacen("value: \"\"", &format!("value: {HAND}"), 1);
    assert_ne!(t, edited, "folder meta must hold `value: \"\"`:\n{t}");
    fs::write(&meta, edited).unwrap();

    let o = open(dir.path()).unwrap();
    let w = o
        .warnings
        .iter()
        .find(|w| w.code == "vars.secret_in_file")
        .unwrap_or_else(|| panic!("no vars.secret_in_file: {:?}", o.warnings));
    assert_eq!(w.args.get("name").map(String::as_str), Some("f_token"));
    assert!(
        w.args
            .get("path")
            .is_some_and(|p| p.ends_with("_folder.yaml")),
        "{w:?}"
    );
    let Item::Folder(f) = &o.workspace.collections[0].items[0] else {
        panic!("expected folder")
    };
    assert_eq!(f.variables[0].value, "");
}

// ------------------------------------------------------------------- AC-06 auth

fn basic() -> Auth {
    Auth::Basic(BasicAuth {
        username: "u".into(),
        password: "{{pw}}".into(),
        extra: Extra::new(),
    })
}

/// One fully-populated value per non-trivial variant, its `type` tag and the
/// fixed key order (AC-06.a).
fn variants() -> Vec<(Auth, &'static str, Vec<&'static str>)> {
    let s = |v: &str| Some(v.to_string());
    vec![
        (basic(), "basic", vec!["username", "password"]),
        (
            Auth::Bearer(BearerAuth {
                token: "{{tok}}".into(),
                prefix: s("Token"),
                extra: Extra::new(),
            }),
            "bearer",
            vec!["token", "prefix"],
        ),
        (
            Auth::ApiKey(ApiKeyAuth {
                key: "X-Api-Key".into(),
                value: "{{k}}".into(),
                add_to: AuthPlacement::Query,
                extra: Extra::new(),
            }),
            "api_key",
            vec!["key", "value", "add_to"],
        ),
        (
            Auth::Digest(DigestAuth {
                username: "u".into(),
                password: "p".into(),
                algorithm: Some(DigestAlgorithm::Sha256Sess),
                qop: s("auth"),
                extra: Extra::new(),
            }),
            "digest",
            vec!["username", "password", "algorithm", "qop"],
        ),
        (
            Auth::Oauth2(OAuth2Auth {
                grant: OAuth2Grant::AuthorizationCode,
                token_url: "https://idp/token".into(),
                auth_url: s("https://idp/auth"),
                device_url: s("https://idp/device"),
                client_id: "cid".into(),
                client_secret: s("{{cs}}"),
                scope: s("read write"),
                audience: s("aud"),
                resource: s("res"),
                username: s("u"),
                password: s("p"),
                pkce: true,
                callback_url: s("http://127.0.0.1:9/cb"),
                client_auth: OAuth2ClientAuth::Body,
                token_prefix: s("Bearer"),
                add_to: AuthPlacement::Header,
                auto_refresh: true,
                extra_params: s("a=1"),
                extra: Extra::new(),
            }),
            "oauth2",
            vec![
                "grant",
                "token_url",
                "auth_url",
                "device_url",
                "client_id",
                "client_secret",
                "scope",
                "audience",
                "resource",
                "username",
                "password",
                "pkce",
                "callback_url",
                "client_auth",
                "token_prefix",
                "add_to",
                "auto_refresh",
                "extra_params",
            ],
        ),
        (
            Auth::AwsSigv4(AwsSigV4Auth {
                access_key: "AK".into(),
                secret_key: "{{sk}}".into(),
                session_token: s("st"),
                region: "us-east-1".into(),
                service: "s3".into(),
                add_to: AuthPlacement::Header,
                extra: Extra::new(),
            }),
            "aws_sigv4",
            vec![
                "access_key",
                "secret_key",
                "session_token",
                "region",
                "service",
                "add_to",
            ],
        ),
        (
            Auth::Jwt(JwtAuth {
                algorithm: JwtAlgorithm::Hs256,
                secret: s("{{jwt}}"),
                secret_base64: true,
                private_key: s("pem"),
                key_path: s("keys/k.pem"),
                header_json: s("{\"kid\":\"1\"}"),
                payload_json: "{\"sub\":\"me\"}".into(),
                add_to: AuthPlacement::Query,
                prefix: s("JWT"),
                query_key: s("token"),
                extra: Extra::new(),
            }),
            "jwt",
            vec![
                "algorithm",
                "secret",
                "secret_base64",
                "private_key",
                "key_path",
                "header_json",
                "payload_json",
                "add_to",
                "prefix",
                "query_key",
            ],
        ),
        (
            Auth::Oauth1(OAuth1Auth {
                signature_method: OAuth1Method::HmacSha1,
                consumer_key: "ck".into(),
                consumer_secret: s("cs"),
                token: s("t"),
                token_secret: s("ts"),
                callback: s("http://cb"),
                verifier: s("v"),
                realm: s("r"),
                add_to: OAuth1Placement::Body,
                include_body_hash: true,
                extra: Extra::new(),
            }),
            "oauth1",
            vec![
                "signature_method",
                "consumer_key",
                "consumer_secret",
                "token",
                "token_secret",
                "callback",
                "verifier",
                "realm",
                "add_to",
                "include_body_hash",
            ],
        ),
    ]
}

/// Top-level keys of the `auth:` mapping in `yaml` (2-space indented children).
fn auth_keys(yaml: &str) -> Vec<String> {
    let mut lines = yaml.lines().skip_while(|l| *l != "auth:");
    assert_eq!(lines.next(), Some("auth:"), "no `auth:` key:\n{yaml}");
    lines
        .take_while(|l| l.starts_with("  "))
        .filter(|l| !l.starts_with("   ") && !l.starts_with("  - "))
        .filter_map(|l| l.trim_start().split(':').next().map(String::from))
        .collect()
}

fn with_unknown_key(mut a: Auth) -> Auth {
    let extra = match &mut a {
        Auth::Basic(x) => &mut x.extra,
        Auth::Bearer(x) => &mut x.extra,
        Auth::ApiKey(x) => &mut x.extra,
        Auth::Digest(x) => &mut x.extra,
        Auth::Oauth2(x) => &mut x.extra,
        Auth::AwsSigv4(x) => &mut x.extra,
        Auth::Jwt(x) => &mut x.extra,
        Auth::Oauth1(x) => &mut x.extra,
        Auth::Plugin(x) => &mut x.extra,
        Auth::Inherit | Auth::None => return a,
    };
    extra.insert("x-future".into(), serde_json::Value::String("keep".into()));
    a
}

/// AC-06.a + AC-06.g (fixed cases): every variant on request, folder and
/// collection → `auth: {type: <tag>, …}` in fixed key order, open returns the
/// same value (unknown keys kept), save again is byte-identical.
#[test]
fn ac06_a_every_variant_round_trips_in_every_file_with_fixed_key_order() {
    for (auth, tag, keys) in variants() {
        let dir = tempfile::tempdir().unwrap();
        let mut o = demo(dir.path());
        let auth = with_unknown_key(auth);
        req(&mut o).auth = auth.clone();
        fold(&mut o).auth = auth.clone();
        coll(&mut o).auth = auth.clone();
        save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

        let mut want: Vec<String> = vec!["type".into()];
        want.extend(keys.iter().map(|k| k.to_string()));
        want.push("x-future".into());
        for path in [
            req_file(dir.path()),
            folder_dir(dir.path()).join("_folder.yaml"),
            col_dir(dir.path()).join("_collection.yaml"),
        ] {
            let t = text(&path);
            assert!(
                t.contains(&format!("auth:\n  type: {tag}\n")),
                "{tag} in {}:\n{t}",
                path.display()
            );
            assert_eq!(auth_keys(&t), want, "{tag} key order in {}", path.display());
        }

        let first = snapshot(dir.path());
        let mut back = open(dir.path()).unwrap();
        assert!(back.warnings.is_empty(), "{tag}: {:?}", back.warnings);
        assert_eq!(req(&mut back).auth, auth, "{tag}: request");
        assert_eq!(fold(&mut back).auth, auth, "{tag}: folder");
        assert_eq!(coll(&mut back).auth, auth, "{tag}: collection");
        save(&back.workspace, dir.path(), &mut back.file_index).unwrap();
        assert_eq!(
            changed(&first, &snapshot(dir.path())),
            Vec::<String>::new(),
            "{tag}: second save must not change bytes"
        );
    }
}

/// AC-06.b: Basic in a `.req.yaml` is exactly this block.
#[test]
fn ac06_b_basic_auth_yaml_block() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    req(&mut o).auth = basic();
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let t = text(&req_file(dir.path()));
    assert!(
        t.contains("auth:\n  type: basic\n  username: u\n  password: \"{{pw}}\"\n"),
        "{t}"
    );
    assert_eq!(
        read_request_file(&req_file(dir.path())).unwrap().auth,
        basic()
    );
}

/// AC-06.c: Inherit writes no `auth` key, None writes `auth:\n  type: none\n`;
/// a workspace holding only those stays below format 4.
#[test]
fn ac06_c_inherit_and_none_layout_keep_format_below_4() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    req(&mut o).auth = Auth::None;
    fold(&mut o).auth = Auth::Inherit;
    coll(&mut o).auth = Auth::None;
    o.workspace.variables.push(var("plain", "1"));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();

    assert!(text(&req_file(dir.path())).contains("auth:\n  type: none\n"));
    assert!(text(&col_dir(dir.path()).join("_collection.yaml")).contains("auth:\n  type: none\n"));
    let f = text(&folder_dir(dir.path()).join("_folder.yaml"));
    assert!(!f.lines().any(|l| l.starts_with("auth:")), "{f}");
    assert_eq!(format_version(dir.path()), 3);
}

/// AC-06.d: any non-Inherit/None auth on a request, folder or collection →
/// `format_version: 4`.
#[test]
fn ac06_d_non_trivial_auth_anywhere_raises_format_to_4() {
    type Set = fn(&mut Opened, Auth);
    let places: [(&str, Set); 3] = [
        ("request", |o, a| req(o).auth = a),
        ("folder", |o, a| fold(o).auth = a),
        ("collection", |o, a| coll(o).auth = a),
    ];
    for (place, set) in places {
        for (auth, tag, _) in variants() {
            let dir = tempfile::tempdir().unwrap();
            let mut o = demo(dir.path());
            assert!(format_version(dir.path()) < 4);
            set(&mut o, auth);
            save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
            let m = text(&manifest(dir.path()));
            assert!(
                m.contains("format_version: 4\n"),
                "{tag} on {place} must raise format_version to 4:\n{m}"
            );
        }
    }
}

/// AC-06.e: an unknown auth `type` → `workspace.parse` naming that file and the
/// line; other files still parse.
#[test]
fn ac06_e_unknown_auth_type_is_parse_error_for_that_file_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = demo(dir.path());
    fold(&mut o).items.push(Item::Request(request("Other")));
    save(&o.workspace, dir.path(), &mut o.file_index).unwrap();
    let login = req_file(dir.path());
    let t = text(&login);
    let broken = format!("{t}auth:\n  type: kerberos\n  principal: me\n");
    let auth_line = broken.lines().position(|l| l == "auth:").unwrap() as u64 + 1;
    fs::write(&login, &broken).unwrap();

    let err = open(dir.path()).expect_err("open must fail");
    assert_eq!(err.code(), "workspace.parse");
    let WorkspaceError::Parse { path, line, .. } = &err else {
        panic!("expected Parse, got {err:?}")
    };
    assert!(path.ends_with("login.req.yaml"), "path: {}", path.display());
    assert!(
        (auth_line..=auth_line + 1).contains(line),
        "line {line} must point at the auth block (line {auth_line}): {err}"
    );
    assert_eq!(
        read_request_file(&folder_dir(dir.path()).join("other.req.yaml"))
            .unwrap()
            .name,
        "Other"
    );
}
