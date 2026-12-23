//! Fixture of the source control suite: the isolated Git environment (no global or
//! system config, identity `Ada <ada@example.test>`), a `git` runner, scenario G
//! (workspace `W` pushed to bare remote `R`, teammate clone `T`) and scenario C (both
//! sides change `Create order`; `W` stages, commits and pulls through the engine into a
//! conflict), plain repositories for the `sendrook_git` checks, fake HTTP servers (401,
//! hanging), event waits and `eventually`.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::future::Future;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Output};
use std::sync::Arc;
use std::time::Duration;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_git::{Cli, GitCommand, GitEnv, GitSpawner};
use sendrook_model::{
    GitFile, GitMark, GitStatus, GitSyncKind, Id, KeyValue, NewItem, ParentRef, RequestEdit,
    TreeNode, WorkspaceTemplate,
};
use sendrook_process::{EnvOp, Group, Io, Spec};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Instant, sleep, timeout};

/// Upper bound of every awaited event.
pub const WAIT: Duration = Duration::from_secs(5);
/// A change outside the app shows within this long.
pub const BUDGET: Duration = Duration::from_secs(2);
/// Window in which "no event" is checked.
pub const QUIET: Duration = Duration::from_millis(2500);
/// A cancelled Git operation ends within this long.
pub const CANCEL_BUDGET: Duration = Duration::from_secs(1);

pub const CREATE_ORDER: &str = "collections/shop/create-order.req.yaml";
pub const LIST_ORDERS: &str = "collections/shop/list-orders.req.yaml";
pub const DELETE_ORDER: &str = "collections/shop/admin/delete-order.req.yaml";
pub const ADMIN_FOLDER: &str = "collections/shop/admin/_folder.yaml";

// ---------------------------------------------------------------- git

/// Git environment of the tests: no global or system config, identity
/// `Ada <ada@example.test>`.
pub fn git_env() -> Vec<(String, String)> {
    let mut env = base_env();
    for (k, v) in [
        ("GIT_AUTHOR_NAME", "Ada"),
        ("GIT_AUTHOR_EMAIL", "ada@example.test"),
        ("GIT_COMMITTER_NAME", "Ada"),
        ("GIT_COMMITTER_EMAIL", "ada@example.test"),
    ] {
        env.push((k.to_owned(), v.to_owned()));
    }
    env
}

/// [`git_env`] without an identity: Git may not guess one either.
pub fn no_identity_env() -> Vec<(String, String)> {
    let mut env = base_env();
    for (k, v) in [
        ("GIT_CONFIG_COUNT", "1"),
        ("GIT_CONFIG_KEY_0", "user.useConfigOnly"),
        ("GIT_CONFIG_VALUE_0", "true"),
    ] {
        env.push((k.to_owned(), v.to_owned()));
    }
    env
}

fn base_env() -> Vec<(String, String)> {
    let global = if cfg!(windows) {
        let empty = std::env::temp_dir().join("sendrook-m10-empty-gitconfig");
        std::fs::write(&empty, "").unwrap();
        empty.to_string_lossy().into_owned()
    } else {
        "/dev/null".to_owned()
    };
    vec![
        ("GIT_CONFIG_GLOBAL".to_owned(), global),
        ("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned()),
    ]
}

/// `git <args>` in `dir` with [`git_env`], `LC_ALL=C`, `main` as the default branch and
/// no line ending conversion.
pub fn git_out(dir: &Path, args: &[&str]) -> Output {
    Command::new("git")
        .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .envs(git_env())
        .env("LC_ALL", "C")
        .output()
        .unwrap()
}

/// [`git_out`]: its stdout; panics when git fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = git_out(dir, args);
    assert!(
        out.status.success(),
        "git {args:?} in {} failed: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A program path that does not exist.
pub fn missing_program() -> PathBuf {
    PathBuf::from("/nonexistent/sendrook-m10/git")
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

pub fn read(dir: &Path, rel: &str) -> String {
    std::fs::read_to_string(dir.join(rel)).unwrap()
}

/// `text` with the line starting with `prefix` replaced by `line`.
pub fn set_line(text: &str, prefix: &str, line: &str) -> String {
    let out: String = text
        .lines()
        .map(|l| {
            if l.starts_with(prefix) {
                format!("{line}\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    assert_ne!(out, text, "no line {prefix:?} in {text}");
    out
}

// ---------------------------------------------------------------- plain repos

/// A repository on `main` whose first commit `init` holds `README`.
pub fn lib_repo() -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = dunce::canonicalize(tmp.path()).unwrap().join("repo");
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    write(&dir, "README", "readme\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    (tmp, dir)
}

/// A bare remote `origin` of `repo` that `main` was pushed to with `-u`.
pub fn lib_remote(repo: &Path) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let r = dunce::canonicalize(tmp.path()).unwrap().join("r.git");
    git(tmp.path(), &["init", "-q", "--bare", &r.to_string_lossy()]);
    let url = format!("file://{}", r.to_string_lossy());
    git(repo, &["remote", "add", "origin", &url]);
    git(repo, &["push", "-q", "-u", "origin", "main"]);
    (tmp, r)
}

/// A clone of bare remote `r` in a new temp folder.
pub fn clone_of(r: &Path) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let t = dunce::canonicalize(tmp.path()).unwrap().join("t");
    let url = format!("file://{}", r.to_string_lossy());
    git(tmp.path(), &["clone", "-q", &url, &t.to_string_lossy()]);
    (tmp, t)
}

/// Starts the commands of a test [`Cli`] with the process crate, as the engine does.
struct ProcessSpawner;

fn spec(cmd: GitCommand<'_>) -> Spec {
    let streams = if cmd.piped { Io::Piped } else { Io::Null };
    let mut spec = Spec::new(cmd.program);
    spec.args = cmd.args.into_iter().map(ToOwned::to_owned).collect();
    spec.cwd = cmd.dir.map(Path::to_owned);
    spec.env = cmd
        .env
        .into_iter()
        .map(|op| match op {
            GitEnv::Set(k, v) => EnvOp::Set(k.to_owned(), v.to_owned()),
            GitEnv::Remove(k) => EnvOp::Remove(k.to_owned()),
        })
        .collect();
    spec.stdin = Io::Null;
    spec.stdout = streams;
    spec.stderr = streams;
    if cmd.detach {
        spec.group = Group::NewSession;
    }
    spec
}

impl GitSpawner for ProcessSpawner {
    fn spawn(&self, cmd: GitCommand<'_>) -> std::io::Result<Child> {
        sendrook_process::spawn(&spec(cmd))
    }

    fn status(&self, cmd: GitCommand<'_>) -> std::io::Result<ExitStatus> {
        sendrook_process::status(&spec(cmd))
    }

    fn kill_tree(&self, child: &mut Child) {
        sendrook_process::kill_tree(child);
    }
}

/// The spawner of the tests' [`Cli`]s.
pub fn spawner() -> Arc<dyn GitSpawner> {
    Arc::new(ProcessSpawner)
}

/// `Cli` running `git` from `PATH` with [`git_env`].
pub fn cli() -> Cli {
    Cli::new("git".into(), None, git_env(), spawner())
}

// ---------------------------------------------------------------- engine

pub fn engine_with(program: Option<PathBuf>, env: Vec<(String, String)>) -> Engine {
    let shared = EngineShared::new(SharedOptions {
        git_program: program,
        git_env: env,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    Engine::with_shared(shared)
}

/// Scenario G: workspace `w` committed and pushed to bare remote `r`, opened in
/// `engine` (watching); `t` is a teammate's clone of `r`.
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

/// Creates request `name` (`method` `url`) under `parent` and saves it.
pub async fn request(
    engine: &Engine,
    parent: ParentRef,
    name: &str,
    method: &str,
    url: &str,
) -> Id {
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

/// Sets the URL of request `id` and saves it.
pub async fn save_url(engine: &Engine, id: Id, url: &str) {
    engine
        .edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();
}

/// Workspace `Shop` with collection `Shop` → `Create order`, `List orders`, folder
/// `Admin` → `Delete order`, created on `engine` at `w`: `(shop, create, list, admin,
/// delete)`.
pub async fn shop_workspace(engine: &Engine, w: &Path) -> (Id, Id, Id, Id, Id) {
    engine
        .create_workspace(w, "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let col = ParentRef::Collection(shop);
    let create = request(engine, col, "Create order", "POST", "{{baseUrl}}/orders").await;
    let list = request(engine, col, "List orders", "GET", "{{baseUrl}}/orders").await;
    let (admin, _) = engine
        .create_item(col, NewItem::Folder, "Admin", None)
        .await
        .unwrap();
    let delete = request(
        engine,
        ParentRef::Folder(admin),
        "Delete order",
        "DELETE",
        "{{baseUrl}}/orders/1",
    )
    .await;
    assert!(w.join(CREATE_ORDER).is_file(), "{CREATE_ORDER}");
    assert!(w.join(LIST_ORDERS).is_file(), "{LIST_ORDERS}");
    assert!(w.join(DELETE_ORDER).is_file(), "{DELETE_ORDER}");
    assert!(w.join(ADMIN_FOLDER).is_file(), "{ADMIN_FOLDER}");
    (shop, create, list, admin, delete)
}

pub async fn scenario_g() -> G {
    scenario_g_with(None, git_env()).await
}

/// [`scenario_g`] on an engine with Git program `program` and Git environment `env`
/// (the fixture's own git commands keep [`git_env`]).
pub async fn scenario_g_with(program: Option<PathBuf>, env: Vec<(String, String)>) -> G {
    let tmp = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(tmp.path()).unwrap();
    let (w, r, t) = (base.join("w"), base.join("remote.git"), base.join("t"));
    let engine = engine_with(program, env);
    let (shop, create_order, list_orders, admin, delete_order) = shop_workspace(&engine, &w).await;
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

/// A workspace `Shop` (collection `Shop` with its requests) outside any repository,
/// open on an engine with [`git_env`] and Git program `program`.
pub struct Plain {
    pub tmp: TempDir,
    pub engine: Engine,
    pub w: PathBuf,
}

pub async fn plain(program: Option<PathBuf>) -> Plain {
    let tmp = tempfile::tempdir().unwrap();
    let w = dunce::canonicalize(tmp.path()).unwrap().join("w");
    let engine = engine_with(program, git_env());
    shop_workspace(&engine, &w).await;
    assert!(
        git_out(&w, &["rev-parse", "--git-dir"]).status.code() != Some(0),
        "temp folder is inside a repository"
    );
    Plain { tmp, engine, w }
}

impl G {
    /// The teammate changes `rel` with `edit`, commits `message` and pushes.
    pub fn teammate(&self, rel: &str, message: &str, edit: impl FnOnce(String) -> String) {
        let text = read(&self.t, rel);
        write(&self.t, rel, &edit(text));
        git(&self.t, &["commit", "-q", "-am", message]);
        git(&self.t, &["push", "-q"]);
    }

    /// `git_status` after it satisfies `pred`, polled for ≤ [`BUDGET`].
    pub async fn status_where(&self, pred: impl Fn(&GitStatus) -> bool) -> GitStatus {
        status_where(&self.engine, pred).await
    }
}

/// Scenario C from G: `t` sets the `Create order` URL to `{{baseUrl}}/orders/new` with a
/// 5000 ms timeout and pushes; `w` sets it to `{{baseUrl}}/v2/orders` with an enabled
/// `Idempotency-Key` header, then `git_stage` + `git_commit("feat: v2")` +
/// `git_sync(Pull)` through the engine, which stop at a conflict in that file.
pub async fn scenario_c(g: &G) {
    g.teammate(CREATE_ORDER, "feat: new orders", |text| {
        let mut t = set_line(&text, "url:", "url: '{{baseUrl}}/orders/new'");
        t.push_str("settings:\n  timeout_ms: 5000\n");
        t
    });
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
    g.engine
        .git_stage(vec![CREATE_ORDER.into()])
        .await
        .unwrap_or_else(|e| panic!("git_stage: {}", e.code()));
    g.engine
        .git_commit("feat: v2".into())
        .await
        .unwrap_or_else(|e| panic!("git_commit: {}", e.code()));
    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap_or_else(|e| {
            panic!(
                "a pull stopped by a conflict is Ok: {} {:?}",
                e.code(),
                e.args()
            )
        });
    let unmerged = git(&g.w, &["diff", "--name-only", "--diff-filter=U"]);
    assert_eq!(unmerged.trim(), CREATE_ORDER);
}

// ---------------------------------------------------------------- waiting

/// Polls `probe` every 50 ms until it gives `Some` or `budget` runs out.
pub async fn eventually<T, F, Fut>(budget: Duration, mut probe: F) -> Option<T>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Option<T>>,
{
    let deadline = Instant::now() + budget;
    loop {
        if let Some(v) = probe().await {
            return Some(v);
        }
        if Instant::now() >= deadline {
            return None;
        }
        sleep(Duration::from_millis(50)).await;
    }
}

/// `git_status` of `engine` once it satisfies `pred` (≤ [`BUDGET`]); panics with the
/// last status otherwise.
pub async fn status_where(engine: &Engine, pred: impl Fn(&GitStatus) -> bool) -> GitStatus {
    let deadline = Instant::now() + BUDGET;
    loop {
        let s = engine
            .git_status()
            .await
            .unwrap_or_else(|e| panic!("git_status: {} {:?}", e.code(), e.args()));
        if pred(&s) {
            return s;
        }
        assert!(
            Instant::now() < deadline,
            "status not reached within {BUDGET:?}; last: {s:#?}"
        );
        sleep(Duration::from_millis(50)).await;
    }
}

/// The next value on `rx` matching `pred` within `budget`; `None` when none came.
pub async fn recv_where<T: Clone>(
    rx: &mut Receiver<T>,
    budget: Duration,
    mut pred: impl FnMut(&T) -> bool,
) -> Option<T> {
    let deadline = Instant::now() + budget;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(v)) if pred(&v) => return Some(v),
            Ok(Ok(_)) | Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) | Err(_) => return None,
        }
    }
}

/// Drops whatever is queued on `rx` after things settle for 500 ms.
pub async fn settle<T: Clone>(rx: &mut Receiver<T>) {
    use tokio::sync::broadcast::error::TryRecvError;
    sleep(Duration::from_millis(500)).await;
    while !matches!(
        rx.try_recv(),
        Err(TryRecvError::Empty) | Err(TryRecvError::Closed)
    ) {}
}

// ---------------------------------------------------------------- lookups

/// Code and args of an engine error.
pub fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

pub fn mark(s: &GitStatus, id: Id) -> Option<GitMark> {
    s.items.iter().find(|m| m.id == id).map(|m| m.mark)
}

pub fn file<'a>(s: &'a GitStatus, path: &str) -> Option<&'a GitFile> {
    s.files.iter().find(|f| f.path == path)
}

pub fn node(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            node(&n.children, id)
        }
    })
}

// ---------------------------------------------------------------- servers

/// A server on `127.0.0.1` answering every request `401 Unauthorized` with
/// `WWW-Authenticate: Basic realm="r"`; its port.
pub fn unauthorized_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"r\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            });
        }
    });
    port
}

/// A server on `127.0.0.1` that accepts connections and never answers; its port.
pub fn hanging_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    port
}
