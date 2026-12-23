//! Shared fixtures of the source control tests: the isolated Git environment, a
//! `git` runner and scenarios G (workspace `W` pushed to remote `R`, teammate clone
//! `T`) and C (both sides change `Create order`, `W` pulls into a conflict).
// Helpers shared by several test modules; not each module uses each one.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{Id, KeyValue, NewItem, ParentRef, RequestEdit, WorkspaceTemplate};
use tempfile::TempDir;

/// Git environment of the tests: no global or system config, identity
/// `Ada <ada@example.test>`.
pub fn git_env() -> Vec<(String, String)> {
    let global = if cfg!(windows) {
        let empty = std::env::temp_dir().join("sendrook-git-empty-config");
        std::fs::write(&empty, "").unwrap();
        empty.to_string_lossy().into_owned()
    } else {
        "/dev/null".to_owned()
    };
    [
        ("GIT_CONFIG_GLOBAL", global.as_str()),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_AUTHOR_NAME", "Ada"),
        ("GIT_AUTHOR_EMAIL", "ada@example.test"),
        ("GIT_COMMITTER_NAME", "Ada"),
        ("GIT_COMMITTER_EMAIL", "ada@example.test"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

/// `git <args>` in `dir` with [`git_env`], `main` as the default branch and no
/// line ending conversion.
fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .envs(git_env())
        .output()
        .unwrap()
}

/// [`run`]: its stdout; panics when git fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, args);
    assert!(
        out.status.success(),
        "git {args:?} in {} failed: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Scenario G: workspace `w` committed and pushed to bare remote `r`, opened in
/// `engine` (watching, with [`git_env`]); `t` is a teammate's clone of `r`.
pub struct G {
    pub tmp: TempDir,
    pub engine: Engine,
    pub w: PathBuf,
    pub r: PathBuf,
    pub t: PathBuf,
    pub create_order: Id,
    pub list_orders: Id,
    pub delete_order: Id,
    pub admin: Id,
    pub shop: Id,
}

impl G {
    /// File of `create_order`, relative to the workspace root.
    pub const CREATE_ORDER: &'static str = "collections/shop/create-order.req.yaml";
}

/// Creates request `name` (`method` `url`) under `parent` and saves it.
async fn request(engine: &Engine, parent: ParentRef, name: &str, method: &str, url: &str) -> Id {
    let (id, _) = engine
        .create_item(parent, NewItem::Request, name, None)
        .await
        .unwrap();
    engine
        .edit_request(id, RequestEdit::Method(method.into()))
        .await
        .unwrap();
    engine
        .edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();
    id
}

pub async fn scenario_g() -> G {
    let tmp = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(tmp.path()).unwrap();
    let (w, r, t) = (base.join("w"), base.join("remote.git"), base.join("t"));
    let shared = EngineShared::new(SharedOptions {
        git_env: git_env(),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let engine = Engine::with_shared(shared);
    engine
        .create_workspace(&w, "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let create_order = request(
        &engine,
        ParentRef::Collection(shop),
        "Create order",
        "POST",
        "{{baseUrl}}/orders",
    )
    .await;
    let list_orders = request(
        &engine,
        ParentRef::Collection(shop),
        "List orders",
        "GET",
        "{{baseUrl}}/orders",
    )
    .await;
    let (admin, _) = engine
        .create_item(ParentRef::Collection(shop), NewItem::Folder, "Admin", None)
        .await
        .unwrap();
    let delete_order = request(
        &engine,
        ParentRef::Folder(admin),
        "Delete order",
        "DELETE",
        "{{baseUrl}}/orders/1",
    )
    .await;
    assert!(w.join(G::CREATE_ORDER).is_file(), "{}", G::CREATE_ORDER);
    assert!(w.join("collections/shop/admin/_folder.yaml").is_file());

    git(&base, &["init", "-q", "--bare", &r.to_string_lossy()]);
    git(&w, &["init", "-q"]);
    git(&w, &["add", "-A"]);
    git(&w, &["commit", "-q", "-m", "init"]);
    let url = format!("file://{}", r.to_string_lossy());
    git(&w, &["remote", "add", "origin", &url]);
    git(&w, &["push", "-q", "-u", "origin", "main"]);
    engine.open_workspace(&w).await.unwrap();
    git(&base, &["clone", "-q", &url, &t.to_string_lossy()]);
    G {
        tmp,
        engine,
        w,
        r,
        t,
        create_order,
        list_orders,
        delete_order,
        admin,
        shop,
    }
}

/// Scenario C from G: `t` sets the `Create order` URL to `{{baseUrl}}/orders/new`
/// with a 5000 ms timeout and pushes; `w` sets it to `{{baseUrl}}/v2/orders` with an
/// enabled `Idempotency-Key` header through the engine, commits `feat: v2` and pulls
/// with the git command line, which stops at a conflict in that file.
pub async fn scenario_c(g: &G) {
    let theirs = g.t.join(G::CREATE_ORDER);
    let text = std::fs::read_to_string(&theirs).unwrap();
    let mut edited: String = text
        .lines()
        .map(|line| {
            if line.starts_with("url:") {
                "url: '{{baseUrl}}/orders/new'\n".to_owned()
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    assert_ne!(edited, text, "no url line in {text}");
    edited.push_str("settings:\n  timeout_ms: 5000\n");
    std::fs::write(&theirs, edited).unwrap();
    git(&g.t, &["commit", "-q", "-am", "feat: new orders"]);
    git(&g.t, &["push", "-q"]);

    let id = g.create_order;
    g.engine
        .edit_request(id, RequestEdit::Url("{{baseUrl}}/v2/orders".into()))
        .await
        .unwrap();
    g.engine
        .edit_request(
            id,
            RequestEdit::Headers(vec![KeyValue::new("Idempotency-Key", "{{$uuid}}")]),
        )
        .await
        .unwrap();
    g.engine.save_request(id).await.unwrap();
    git(&g.w, &["add", "-A"]);
    git(&g.w, &["commit", "-q", "-m", "feat: v2"]);
    let pull = run(&g.w, &["pull", "-q", "--no-rebase", "--no-edit"]);
    assert!(!pull.status.success(), "the pull merged without a conflict");
    let unmerged = git(&g.w, &["diff", "--name-only", "--diff-filter=U"]);
    assert_eq!(unmerged.trim(), G::CREATE_ORDER);
}
