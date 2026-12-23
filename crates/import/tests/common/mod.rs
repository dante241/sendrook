//! Helpers shared by the import/export test suites (golden files, sample requests).
// Each test binary uses its own subset.
#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sendrook_import::Imported;
use sendrook_model::{
    AuthPlacement, HeaderOrigin, HeaderOriginKind, Id, Item, RawLang, RequestSettings,
    ResolvedBody, ResolvedHeader, ResolvedPart, ResolvedPartValue, ResolvedRequest, SecretScope,
    WireAuth, to_yaml,
};

/// `imported` with every id replaced by a fixed ULID numbered in order of first
/// appearance (collection trees, environments, examples, secrets), references included.
pub fn renumber(mut imported: Imported) -> Imported {
    let mut ids = Renumber::default();
    for c in &mut imported.collections {
        c.id = ids.id(c.id);
        renumber_items(&mut ids, &mut c.items);
    }
    for env in &mut imported.environments {
        env.id = ids.id(env.id);
    }
    for e in &mut imported.examples {
        e.example.id = ids.id(e.example.id);
        e.example.request_id = ids.id(e.example.request_id);
    }
    for s in &mut imported.secrets {
        match &mut s.scope {
            SecretScope::Environment { id }
            | SecretScope::Collection { id }
            | SecretScope::Folder { id } => *id = ids.id(*id),
            SecretScope::Globals
            | SecretScope::ClientCert { .. }
            | SecretScope::Proxy { .. }
            | SecretScope::Ai { .. }
            | SecretScope::McpServer => {}
        }
    }
    imported
}

#[derive(Default)]
struct Renumber {
    map: HashMap<Id, Id>,
    next: u32,
}

impl Renumber {
    fn id(&mut self, old: Id) -> Id {
        let next = &mut self.next;
        *self.map.entry(old).or_insert_with(|| {
            *next += 1;
            format!("{:026}", *next)
                .parse()
                .expect("digits are a valid ULID")
        })
    }
}

fn renumber_items(ids: &mut Renumber, items: &mut [Item]) {
    for item in items {
        match item {
            Item::Folder(f) => {
                f.id = ids.id(f.id);
                renumber_items(ids, &mut f.items);
            }
            Item::Request(r) => r.id = ids.id(r.id),
        }
    }
}

/// Compares `actual` as YAML with the file at `expected`; `SENDROOK_BLESS=1` rewrites it.
pub fn assert_golden(expected: &Path, actual: &Imported) {
    let yaml = to_yaml(actual).expect("Imported serializes to YAML");
    if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") {
        if let Some(dir) = expected.parent() {
            std::fs::create_dir_all(dir).expect("create golden dir");
        }
        std::fs::write(expected, &yaml).expect("write golden file");
        return;
    }
    let want = std::fs::read_to_string(expected).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (run with SENDROOK_BLESS=1 to create it)",
            expected.display()
        )
    });
    assert_eq!(yaml, want, "golden {} differs", expected.display());
}

/// `rel` under `root`, joined with `/` on every platform: the goldens hold POSIX paths,
/// and `Path::join` would put the host separator between the two.
pub fn under(root: &Path, rel: &str) -> PathBuf {
    PathBuf::from(format!("{}/{rel}", root.display()))
}

/// Sample resolved requests for the snippet renderers; file paths are absolute under `root`.
pub fn cases(root: &Path) -> Vec<(&'static str, ResolvedRequest)> {
    let base = "https://api.example.com";
    vec![
        (
            "get",
            request(
                "GET",
                &format!("{base}/items"),
                &[("page", "2"), ("q", "a b&c")],
                &[("Accept", "application/json")],
                ResolvedBody::None,
            ),
        ),
        (
            "json_post",
            request(
                "POST",
                &format!("{base}/items"),
                &[],
                &[("Content-Type", "application/json")],
                ResolvedBody::Raw {
                    lang: RawLang::Json,
                    text: r#"{"name":"Widget","tags":["a","b"]}"#.into(),
                },
            ),
        ),
        (
            "form_dup_keys",
            request(
                "POST",
                &format!("{base}/login"),
                &[],
                &[],
                ResolvedBody::FormUrlencoded(vec![
                    ("tag".into(), "a".into()),
                    ("tag".into(), "b".into()),
                    ("note x".into(), "1&2=3".into()),
                ]),
            ),
        ),
        (
            "multipart_file",
            request(
                "POST",
                &format!("{base}/upload"),
                &[],
                &[],
                ResolvedBody::Multipart(vec![
                    ResolvedPart {
                        name: "title".into(),
                        value: ResolvedPartValue::Text("Holiday".into()),
                    },
                    ResolvedPart {
                        name: "photo".into(),
                        value: ResolvedPartValue::File {
                            path: under(root, "files/r.png"),
                            file_name: "r.png".into(),
                            content_type: Some("image/png".into()),
                        },
                    },
                ]),
            ),
        ),
        (
            "binary",
            request(
                "PUT",
                &format!("{base}/blobs/1"),
                &[],
                &[("Content-Type", "application/octet-stream")],
                ResolvedBody::Binary(under(root, "data.bin")),
            ),
        ),
        (
            "unicode_quotes",
            request(
                "POST",
                &format!("{base}/notes"),
                &[("tag", "café")],
                &[
                    ("Content-Type", "text/plain; charset=utf-8"),
                    ("X-Note", r#"it's "quoted" — ü"#),
                ],
                ResolvedBody::Raw {
                    lang: RawLang::Text,
                    text: "Grüße, it's \"fine\" \\ $HOME `x`\nline 2".into(),
                },
            ),
        ),
        (
            "head",
            request(
                "HEAD",
                &format!("{base}/health"),
                &[],
                &[],
                ResolvedBody::None,
            ),
        ),
        (
            "digest",
            ResolvedRequest {
                auth: WireAuth::Digest {
                    username: "alice".into(),
                    password: "s3cret".into(),
                    algorithm: None,
                    qop: None,
                },
                ..request(
                    "GET",
                    &format!("{base}/secure"),
                    &[],
                    &[],
                    ResolvedBody::None,
                )
            },
        ),
        (
            "sigv4",
            ResolvedRequest {
                auth: WireAuth::AwsSigV4 {
                    access_key: "AKIDEXAMPLE".into(),
                    secret_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
                    session_token: None,
                    region: "us-east-1".into(),
                    service: "s3".into(),
                    add_to: AuthPlacement::Header,
                },
                ..request(
                    "GET",
                    "https://examplebucket.s3.amazonaws.com/photos/cat.jpg",
                    &[],
                    &[],
                    ResolvedBody::None,
                )
            },
        ),
    ]
}

fn request(
    method: &str,
    url: &str,
    params: &[(&str, &str)],
    headers: &[(&str, &str)],
    body: ResolvedBody,
) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: params
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        headers: headers
            .iter()
            .map(|(name, value)| ResolvedHeader {
                name: (*name).into(),
                value: (*value).into(),
                origin: HeaderOrigin {
                    kind: HeaderOriginKind::Request,
                    id: None,
                    name: None,
                },
            })
            .collect(),
        disabled_auto_headers: vec![],
        body,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}
