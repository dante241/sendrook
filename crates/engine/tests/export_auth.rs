//! T21: `export_snippet` carries the request's wire auth (Digest, AWS SigV4) resolved
//! the same way the send path does (own or inherited, interpolated), without reading
//! secret values into the output: cURL gets `--digest -u 'alice:***'` /
//! `--aws-sigv4 … -u '<key>:***'`, languages without support comment + warn.
//! Everything talks to 127.0.0.1 only (AR-101); nothing is sent.
//!
//! Clauses: AC-08.c (Digest, AWS SigV4 through the engine), AC-11.b, AC-11.e (wire
//! auth secrets never in any language, store never read).

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::sync::Arc;

use common::*;
use sendrook_model::{
    Auth, AuthPlacement, AwsSigV4Auth, DigestAuth, EnvironmentSelection, Extra, Id, Item, Request,
    Snippet, SnippetLang,
};
use sendrook_storage::MemoryStore;

// ---------------------------------------------------------------- fixtures

struct W {
    fx: Fx,
    store: Arc<MemoryStore>,
    dev: Id,
}

/// Collection "C" with auth `coll_auth` holding `items`; env "Dev" with `user = alice`
/// and secret `token` (`s3cr3t` in the injected store), opened.
async fn world(coll_auth: Auth, items: Vec<Item>) -> W {
    let env = environment("Dev", vec![var("user", "alice"), secret_var("token")]);
    let dev = env.id;
    let mut coll = collection("C", items);
    coll.auth = coll_auth;
    let ws = ws_env(vec![coll], env);
    let store = store();
    put(
        &store,
        &store_key(ws.id, &dev.to_string(), "token"),
        "s3cr3t",
    );
    let fx = open(&ws, opts(&store)).await;
    W { fx, store, dev }
}

async fn one(r: &Request) -> W {
    world(Auth::None, vec![Item::Request(r.clone())]).await
}

impl W {
    async fn snippet(&self, id: Id, lang: SnippetLang) -> Snippet {
        self.fx
            .engine
            .export_snippet(id, lang, EnvironmentSelection::Id(self.dev))
            .await
            .unwrap_or_else(|e| panic!("export_snippet: {e:?}"))
    }

    async fn curl(&self, id: Id) -> String {
        self.snippet(id, SnippetLang::Curl).await.text
    }
}

fn digest(username: &str, password: &str) -> Auth {
    Auth::Digest(DigestAuth {
        username: username.into(),
        password: password.into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    })
}

fn sigv4(secret_key: &str, session_token: Option<&str>) -> Auth {
    Auth::AwsSigv4(AwsSigV4Auth {
        access_key: "AKID".into(),
        secret_key: secret_key.into(),
        session_token: session_token.map(Into::into),
        region: "eu-west-1".into(),
        service: "s3".into(),
        add_to: AuthPlacement::Header,
        extra: Extra::new(),
    })
}

fn with_auth(name: &str, auth: Auth) -> Request {
    let mut r = request(name, "GET", "https://api.test/x");
    r.auth = auth;
    r
}

// ---------------------------------------------------------------- AC-08.c

/// AC-08.c: Digest `alice`/`pw-9f3` on the request → `--digest -u 'alice:***'`, the
/// password absent.
#[tokio::test]
async fn ac08_c_digest_gives_digest_flag() {
    let r = with_auth("Digest", digest("alice", "pw-9f3"));
    let w = one(&r).await;
    let text = w.curl(r.id).await;
    assert!(text.contains("--digest"), "{text}");
    assert!(text.contains("-u 'alice:***'"), "{text}");
    assert!(!text.contains("pw-9f3"), "{text}");
}

/// AC-08.c: AWS SigV4 `AKID`, eu-west-1, s3 →
/// `--aws-sigv4 'aws:amz:eu-west-1:s3' -u 'AKID:***'`, the secret key absent.
#[tokio::test]
async fn ac08_c_sigv4_gives_aws_sigv4_flag() {
    let r = with_auth("Sig", sigv4("SECRETKEY", None));
    let w = one(&r).await;
    let text = w.curl(r.id).await;
    assert!(
        text.contains("--aws-sigv4 'aws:amz:eu-west-1:s3'"),
        "{text}"
    );
    assert!(text.contains("-u 'AKID:***'"), "{text}");
    assert!(!text.contains("SECRETKEY"), "{text}");
}

/// Same resolution as the send path: Digest inherited from the collection
/// (request auth `Inherit`) → `--digest -u 'alice:***'`.
#[tokio::test]
async fn inherited_digest_gives_digest_flag() {
    let r = with_auth("Inherit", Auth::Inherit);
    let w = world(digest("alice", "pw"), vec![Item::Request(r.clone())]).await;
    let text = w.curl(r.id).await;
    assert!(text.contains("--digest"), "{text}");
    assert!(text.contains("-u 'alice:***'"), "{text}");
}

/// Same resolution as the send path: the Digest username `{{user}}` is interpolated
/// with the chosen environment → `-u 'alice:***'`.
#[tokio::test]
async fn digest_username_interpolated() {
    let r = with_auth("DigestVar", digest("{{user}}", "pw"));
    let w = one(&r).await;
    let text = w.curl(r.id).await;
    assert!(text.contains("--digest"), "{text}");
    assert!(text.contains("-u 'alice:***'"), "{text}");
}

// ---------------------------------------------------------------- other languages

/// Languages without Digest support comment + warn as their renderers do (reqwest):
/// at least one warning, the password absent.
#[tokio::test]
async fn digest_unsupported_language_warns() {
    let r = with_auth("Digest", digest("alice", "pw-9f3"));
    let w = one(&r).await;
    let s = w.snippet(r.id, SnippetLang::RustReqwest).await;
    assert!(!s.warnings.is_empty(), "{}", s.text);
    assert!(!s.text.contains("pw-9f3"), "{}", s.text);
}

/// Languages without SigV4 support comment + warn (Python requests): at least one
/// warning, the secret key absent.
#[tokio::test]
async fn sigv4_unsupported_language_warns() {
    let r = with_auth("Sig", sigv4("SECRETKEY", None));
    let w = one(&r).await;
    let s = w.snippet(r.id, SnippetLang::PythonRequests).await;
    assert!(!s.warnings.is_empty(), "{}", s.text);
    assert!(!s.text.contains("SECRETKEY"), "{}", s.text);
}

// ---------------------------------------------------------------- AC-11.b / AC-11.e

/// AC-11.b: Digest password `{{token}}` (secret) → cURL still carries the flag, the
/// store is never read during export (any language) and `s3cr3t` appears nowhere.
#[tokio::test]
async fn ac11_b_secret_digest_password_store_not_read() {
    let r = with_auth("DigestSecret", digest("alice", "{{token}}"));
    let w = one(&r).await;
    let before = w.store.get_calls();
    let text = w.curl(r.id).await;
    assert!(text.contains("-u 'alice:***'"), "{text}");
    for lang in SnippetLang::ALL {
        let text = w.snippet(r.id, lang).await.text;
        assert!(!text.contains("s3cr3t"), "{lang:?}:\n{text}");
    }
    assert_eq!(w.store.get_calls(), before, "export read the secret store");
}

/// AC-11.e: SigV4 with a session token and Digest → no language contains the secret
/// key, the session token nor the Digest password.
#[tokio::test]
async fn ac11_e_wire_auth_secrets_never_leak() {
    let sig = with_auth("Sig", sigv4("SECRETKEY", Some("SESSIONTOK")));
    let dig = with_auth("Digest", digest("alice", "pw-digest"));
    let w = world(
        Auth::None,
        vec![Item::Request(sig.clone()), Item::Request(dig.clone())],
    )
    .await;
    for lang in SnippetLang::ALL {
        for (id, needles) in [
            (sig.id, &["SECRETKEY", "SESSIONTOK"][..]),
            (dig.id, &["pw-digest"][..]),
        ] {
            let text = w.snippet(id, lang).await.text;
            for needle in needles {
                assert!(!text.contains(needle), "{lang:?} leaked {needle}:\n{text}");
            }
        }
    }
}
