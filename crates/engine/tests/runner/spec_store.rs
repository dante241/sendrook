// Spec files of the workspace through the engine: list, read, save, create, rename,
// delete (AC-03, AC-04 with .j), lint and docs on the blocking pool (AC-06.h, AC-12.b–c,
// AC-13.f) and the "spec changed" badge of linked collections (AC-21).
//
// Linked collections are written the way a sync commit leaves them (contract › Liên kết):
// collection `extra.openapi = {spec: "specs/pets.yaml", spec_hash: "<16 hex>"}` with
// `spec_hash` = `{:016x}` of `fnv1a64` of the spec bytes at commit, and
// `SpecLink.stale = (hash of the file now ≠ spec_hash)` (D16). The sync preview and
// commit parts of AC-04.j, AC-21.b and AC-21.d are tested with the sync engine.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions, TrashBin};
use sendrook_model::{Id, NewItem, ParentRef, SpecLink, WorkspaceTemplate};
use sendrook_spec::fixture::{PETS_SWAGGER2, PETS_V1, PETS_V2, USERS_SPEC, big_spec};
use sendrook_spec::hash::fnv1a64;
use sendrook_spec::link::{CollectionLink, collection_link, set_collection_link};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_workspace::{SPEC_FILE_LIMIT, spec_revision};
use tempfile::TempDir;
use tokio::time::Instant;

const PETS: &str = "specs/pets.yaml";
const USERS: &str = "specs/users.openapi.yaml";

/// A trash bin moving every path into its own temp folder, recording the paths.
struct Bin {
    got: Mutex<Vec<PathBuf>>,
    store: TempDir,
}

impl TrashBin for Bin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            let n = self.got.lock().unwrap().len();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            fs::rename(p, self.store.path().join(format!("{n}-{name}")))?;
            self.got.lock().unwrap().push(p.clone());
        }
        Ok(())
    }
}

struct Fx {
    tmp: TempDir,
    root: PathBuf,
    data: TempDir,
    bin: Arc<Bin>,
    engine: Engine,
}

fn engine(data: &Path, bin: &Arc<Bin>) -> Engine {
    let store = Arc::new(MemoryStore::default());
    let options = SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store as Arc<dyn SecretStore>,
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    Engine::with_shared(EngineShared::new(options).unwrap())
        .with_trash(bin.clone() as Arc<dyn TrashBin>)
}

/// A new open workspace with `specs` (path under the root, text) written to disk.
async fn fx(specs: &[(&str, &str)]) -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let root = dunce::canonicalize(tmp.path()).unwrap().join("spec-api");
    let data = tempfile::tempdir().unwrap();
    let bin = Arc::new(Bin {
        got: Mutex::new(vec![]),
        store: tempfile::tempdir().unwrap(),
    });
    let engine = engine(data.path(), &bin);
    engine
        .create_workspace(&root, "spec-api", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let fx = Fx {
        tmp,
        root,
        data,
        bin,
        engine,
    };
    for (path, text) in specs {
        fx.put(path, text.as_bytes());
    }
    fx
}

impl Fx {
    fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Writes `bytes` to `rel`, as another program would.
    fn put(&self, rel: &str, bytes: &[u8]) {
        let p = self.path(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.path(rel)).unwrap()
    }

    /// Creates collection `name` linked to `spec` with `spec_hash` = the hash of the
    /// bytes of `spec` now (as right after a sync), then reopens on a new engine.
    async fn linked(self, name: &str, spec: &str) -> (Fx, Id) {
        let (id, _) = self
            .engine
            .create_item(ParentRef::Workspace, NewItem::Collection, name, None)
            .await
            .unwrap();
        let hash = format!("{:016x}", fnv1a64(&fs::read(self.path(spec)).unwrap()));
        let Fx {
            tmp,
            root,
            data,
            bin,
            engine: old,
        } = self;
        drop(old);
        let mut opened = sendrook_workspace::open(&root).unwrap();
        let c = opened
            .workspace
            .collections
            .iter_mut()
            .find(|c| c.id == id)
            .unwrap();
        let link = CollectionLink {
            spec: spec.into(),
            spec_hash: hash,
            sync: BTreeMap::new(),
        };
        set_collection_link(c, &link);
        sendrook_workspace::save(&opened.workspace, &root, &mut opened.file_index).unwrap();
        let engine = engine(data.path(), &bin);
        engine.open_workspace(&root).await.unwrap();
        let fx = Fx {
            tmp,
            root,
            data,
            bin,
            engine,
        };
        (fx, id)
    }

    /// The `spec_list` entry of `path`.
    async fn entry(&self, path: &str) -> sendrook_model::SpecEntry {
        self.engine
            .spec_list()
            .await
            .unwrap()
            .into_iter()
            .find(|e| e.path == path)
            .unwrap_or_else(|| panic!("no entry {path}"))
    }
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Code and args of an engine error.
fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

/// The AC-03 tree.
async fn tree_fx() -> Fx {
    fx(&[
        (USERS, USERS_SPEC),
        (PETS, PETS_V1),
        ("specs/sub/old.json", PETS_SWAGGER2),
        ("specs/notes.txt", "notes"),
        ("specs/.hidden.yaml", PETS_V1),
        ("specs/.tmp123.yaml", PETS_V1),
        ("specs/readme.yaml", "title: x\n"),
    ])
    .await
}

/// A file of `SPEC_FILE_LIMIT + 1` bytes at `rel`.
fn oversized(fx: &Fx, rel: &str) {
    fx.put(rel, b"");
    fs::OpenOptions::new()
        .write(true)
        .open(fx.path(rel))
        .unwrap()
        .set_len(SPEC_FILE_LIMIT + 1)
        .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_a_list_has_four_entries_sorted_by_path() {
    let fx = tree_fx().await;
    let list = fx.engine.spec_list().await.unwrap();
    let paths: Vec<&str> = list.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "specs/pets.yaml",
            "specs/readme.yaml",
            "specs/sub/old.json",
            "specs/users.openapi.yaml"
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_b_users_entry_has_version_counts_and_revision() {
    let fx = tree_fx().await;
    let e = fx.entry(USERS).await;
    assert_eq!(e.name, "users.openapi.yaml");
    assert_eq!(e.version.as_deref(), Some("3.1.0"));
    assert_eq!((e.errors, e.warnings), (1, 2));
    assert!(
        e.revision.len() == 16
            && e.revision
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "{}",
        e.revision
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_c_readme_is_not_openapi_old_json_is_swagger_2() {
    let fx = tree_fx().await;
    let readme = fx.entry("specs/readme.yaml").await;
    assert_eq!((readme.version, readme.errors), (None, 1));
    let old = fx.entry("specs/sub/old.json").await;
    assert_eq!(old.version.as_deref(), Some("2.0"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_d_read_returns_the_file_bytes_and_the_listed_revision() {
    let fx = tree_fx().await;
    let listed = fx.entry(USERS).await;
    let read = fx.engine.spec_read(USERS).await.unwrap();
    assert_eq!(read.path, USERS);
    assert_eq!(read.text.as_bytes(), fs::read(fx.path(USERS)).unwrap());
    assert_eq!(read.revision, listed.revision);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_no_specs_folder_lists_nothing() {
    let fx = fx(&[]).await;
    assert_eq!(fx.engine.spec_list().await.unwrap(), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_f_paths_outside_specs_are_invalid() {
    let fx = tree_fx().await;
    for path in [
        "../sendrook.yaml",
        "/etc/hosts",
        "specs/../x.yaml",
        "collections/a.yaml",
    ] {
        let e = fx.engine.spec_read(path).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.path_invalid".into(), args(&[("path", path)]))
        );
    }
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac03_g_symlink_out_of_the_root_is_invalid_and_not_listed() {
    let fx = tree_fx().await;
    let outside = fx.tmp.path().join("outside.yaml");
    fs::write(&outside, PETS_V1).unwrap();
    std::os::unix::fs::symlink(&outside, fx.path("specs/link.yaml")).unwrap();
    let e = fx.engine.spec_read("specs/link.yaml").await.unwrap_err();
    assert_eq!(err(e).0, "spec.path_invalid");
    let list = fx.engine.spec_list().await.unwrap();
    assert!(list.iter().all(|e| e.path != "specs/link.yaml"), "{list:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_h_missing_spec_is_not_found() {
    let fx = tree_fx().await;
    let e = fx.engine.spec_read("specs/missing.yaml").await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "spec.not_found".into(),
            args(&[("path", "specs/missing.yaml")])
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_i_too_large_and_not_utf8_are_refused() {
    let fx = fx(&[]).await;
    oversized(&fx, "specs/big.yaml");
    let e = fx.engine.spec_read("specs/big.yaml").await.unwrap_err();
    let (bytes, max) = (
        (SPEC_FILE_LIMIT + 1).to_string(),
        SPEC_FILE_LIMIT.to_string(),
    );
    assert_eq!(
        err(e),
        (
            "spec.too_large".into(),
            args(&[("bytes", &bytes), ("max", &max)])
        )
    );
    fx.put("specs/bin.yaml", &[0xff, 0xfe, 0x00]);
    let e = fx.engine.spec_read("specs/bin.yaml").await.unwrap_err();
    assert_eq!(
        err(e),
        ("spec.not_utf8".into(), args(&[("path", "specs/bin.yaml")]))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_j_not_utf8_entry_is_listed_without_lint() {
    let bytes = [0xff, 0xfe, b'a'];
    let fx = fx(&[]).await;
    fx.put("specs/bin.yaml", &bytes);
    let e = fx.entry("specs/bin.yaml").await;
    assert_eq!((e.version, e.errors, e.warnings), (None, 1, 0));
    assert_eq!(e.revision, spec_revision(&bytes));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_save_writes_the_text_atomically_with_a_new_revision() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let read = fx.engine.spec_read(PETS).await.unwrap();
    let text2 = format!("{}\n# keep me\n", read.text);
    let rev = fx
        .engine
        .spec_save(PETS, &text2, Some(&read.revision))
        .await
        .unwrap();
    assert_ne!(rev, read.revision);
    assert_eq!(fs::read(fx.path(PETS)).unwrap(), text2.as_bytes());
    for e in fs::read_dir(fx.path("specs")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!name.starts_with(".tmp"), "left over {name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_comments_key_order_and_anchors_are_kept() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let read = fx.engine.spec_read(PETS).await.unwrap();
    let text = "# keep me\nopenapi: 3.0.3\npaths: {}\ninfo: &i\n  version: 1.0.0\n  title: T\nx-copy: *i\n";
    fx.engine
        .spec_save(PETS, text, Some(&read.revision))
        .await
        .unwrap();
    assert_eq!(fx.text(PETS), text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_save_over_an_outside_change_is_refused() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    let read = fx.engine.spec_read(PETS).await.unwrap();
    fx.put(PETS, PETS_V2.as_bytes());
    let e = fx
        .engine
        .spec_save(PETS, USERS_SPEC, Some(&read.revision))
        .await
        .unwrap_err();
    assert_eq!(
        err(e),
        ("spec.changed_on_disk".into(), args(&[("path", PETS)]))
    );
    assert_eq!(fx.text(PETS), PETS_V2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_save_without_revision_overwrites() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.engine.spec_read(PETS).await.unwrap();
    fx.put(PETS, PETS_V2.as_bytes());
    fx.engine.spec_save(PETS, USERS_SPEC, None).await.unwrap();
    assert_eq!(fx.text(PETS), USERS_SPEC);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_create_writes_the_starter_text_that_lints_clean() {
    // Starter text (contract › Engine): `openapi: 3.1.0` / `info:` / `  title: <name as
    // a YAML string>` / `  version: 1.0.0` / `servers:` / `  - url: http://localhost:8080`
    // / `paths: {}`.
    let fx = fx(&[]).await;
    let created = fx.engine.spec_create("Users API").await.unwrap();
    assert_eq!(created.path, "specs/users-api.yaml");
    let t = &created.text;
    assert!(t.starts_with("openapi: 3.1.0\ninfo:\n  title: "), "{t}");
    assert!(
        t.contains("\n  version: 1.0.0\nservers:\n  - url: http://localhost:8080\npaths: {}"),
        "{t}"
    );
    assert_eq!(fx.text("specs/users-api.yaml"), *t);
    let lint = sendrook_spec::lint(t);
    assert_eq!((lint.errors, lint.warnings), (0, 0), "{lint:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_second_create_of_the_same_name_gets_a_suffix() {
    let fx = fx(&[]).await;
    fx.engine.spec_create("Users API").await.unwrap();
    let second = fx.engine.spec_create("Users API").await.unwrap();
    assert_eq!(second.path, "specs/users-api-2.yaml");
    assert!(fx.path("specs/users-api.yaml").is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_rename_moves_the_file_refuses_existing_and_missing() {
    let fx = fx(&[(USERS, USERS_SPEC)]).await;
    fx.engine.spec_create("Users API").await.unwrap();
    let path = fx
        .engine
        .spec_rename("specs/users-api.yaml", "Accounts")
        .await
        .unwrap();
    assert_eq!(path, "specs/accounts.yaml");
    assert!(fx.path("specs/accounts.yaml").is_file());
    assert!(!fx.path("specs/users-api.yaml").exists());
    let e = fx.engine.spec_rename(USERS, "Accounts").await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "spec.exists".into(),
            args(&[("path", "specs/accounts.yaml")])
        )
    );
    let e = fx
        .engine
        .spec_rename("specs/nope.yaml", "Other")
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "spec.not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_h_delete_moves_the_file_to_the_trash() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    fx.engine.spec_delete(PETS).await.unwrap();
    assert!(!fx.path(PETS).exists());
    let got = fx.bin.got.lock().unwrap().clone();
    assert!(got.iter().any(|p| p.ends_with(PETS)), "{got:?}");
    let list = fx.engine.spec_list().await.unwrap();
    assert!(list.iter().all(|e| e.path != PETS), "{list:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_i_invalid_names_are_refused_by_create_and_rename() {
    let fx = fx(&[(PETS, PETS_V1)]).await;
    for name in ["", "  ", "../x", "a/b", "a\\b", "a\u{7}b"] {
        let e = fx.engine.spec_create(name).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.path_invalid".into(), args(&[("path", name)])),
            "create {name:?}"
        );
        let e = fx.engine.spec_rename(PETS, name).await.unwrap_err();
        assert_eq!(
            err(e),
            ("spec.path_invalid".into(), args(&[("path", name)])),
            "rename {name:?}"
        );
    }
    assert_eq!(fx.text(PETS), PETS_V1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_j_rename_relinks_collections_of_the_old_path() {
    let (fx, id) = fx(&[(PETS, PETS_V1)]).await.linked("Pets API", PETS).await;
    let path = fx.engine.spec_rename(PETS, "Animals").await.unwrap();
    assert_eq!(path, "specs/animals.yaml");
    let ws = sendrook_workspace::open(&fx.root).unwrap().workspace;
    let c = ws.collections.iter().find(|c| c.id == id).unwrap();
    assert_eq!(collection_link(c).unwrap().spec, "specs/animals.yaml");
    let e = fx.entry("specs/animals.yaml").await;
    assert_eq!(
        e.collections,
        vec![SpecLink {
            collection: id,
            name: "Pets API".into(),
            stale: false,
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_h_engine_lint_equals_the_pure_lint() {
    let fx = fx(&[]).await;
    let got = fx.engine.spec_lint(USERS_SPEC.into()).await.unwrap();
    assert_eq!(got, sendrook_spec::lint(USERS_SPEC));
}

#[tokio::test]
async fn ac12_b_engine_lint_runs_on_the_blocking_pool() {
    // Single-threaded runtime: a lint on the runtime thread would hold the 10 ms sleep
    // until it finishes.
    let fx = fx(&[]).await;
    let text = big_spec(1600);
    let lint = async {
        let r = fx.engine.spec_lint(text).await.unwrap();
        (r, Instant::now())
    };
    let slept = async {
        tokio::time::sleep(Duration::from_millis(10)).await;
        Instant::now()
    };
    let ((lint, linted), slept) = tokio::join!(lint, slept);
    assert_eq!((lint.paths, lint.operations), (1600, 3200));
    assert!(slept < linted, "the sleep waited for the lint");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_oversized_entry_is_listed_without_lint() {
    let fx = fx(&[]).await;
    oversized(&fx, "specs/big.yaml");
    let e = fx.entry("specs/big.yaml").await;
    assert_eq!((e.version, e.errors, e.warnings), (None, 0, 0));
    let e = fx.engine.spec_read("specs/big.yaml").await.unwrap_err();
    assert_eq!(err(e).0, "spec.too_large");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_f_engine_doc_returns_the_pure_doc_result() {
    let fx = fx(&[]).await;
    assert_eq!(
        fx.engine.spec_doc(PETS_V1.into()).await.unwrap(),
        sendrook_spec::doc(PETS_V1).unwrap()
    );
    let unsupported = PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1);
    let cases = [
        ("openapi: [3.0\n", "spec.syntax", None),
        (PETS_SWAGGER2, "spec.version_unsupported", Some("2.0")),
        (&unsupported, "spec.version_unsupported", Some("3.2.0")),
    ];
    for (text, code, version) in cases {
        let pure = sendrook_spec::doc(text).unwrap_err();
        let e = fx.engine.spec_doc(text.to_string()).await.unwrap_err();
        assert_eq!(e.code(), code, "{text}");
        assert_eq!((e.code(), e.args()), (pure.code(), pure.args()), "{text}");
        if let Some(v) = version {
            assert_eq!(e.args(), args(&[("version", v)]));
        } else {
            let keys: Vec<String> = e.args().into_keys().collect();
            assert_eq!(keys, ["column", "line"]);
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_a_linked_collection_is_listed_fresh_after_sync() {
    let (fx, id) = fx(&[(PETS, PETS_V1)]).await.linked("Pets API", PETS).await;
    assert_eq!(
        fx.entry(PETS).await.collections,
        vec![SpecLink {
            collection: id,
            name: "Pets API".into(),
            stale: false,
        }]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_a_comment_line_makes_the_link_stale() {
    let (fx, _) = fx(&[(PETS, PETS_V1)]).await.linked("Pets API", PETS).await;
    fx.put(PETS, format!("{PETS_V1}# note\n").as_bytes());
    let links = fx.entry(PETS).await.collections;
    assert_eq!(links.len(), 1, "{links:?}");
    assert!(links[0].stale, "{links:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_c_two_linked_collections_give_two_links() {
    let (fx, a) = fx(&[(PETS, PETS_V1)]).await.linked("Pets API", PETS).await;
    let (fx, b) = fx.linked("Pets copy", PETS).await;
    let mut got: Vec<(Id, String)> = fx
        .entry(PETS)
        .await
        .collections
        .into_iter()
        .map(|l| (l.collection, l.name))
        .collect();
    got.sort();
    let mut want = vec![(a, "Pets API".to_string()), (b, "Pets copy".to_string())];
    want.sort();
    assert_eq!(got, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_link_to_a_deleted_spec_is_in_no_entry() {
    let (fx, _) = fx(&[(PETS, PETS_V1), (USERS, USERS_SPEC)])
        .await
        .linked("Pets API", PETS)
        .await;
    fs::remove_file(fx.path(PETS)).unwrap();
    let list = fx.engine.spec_list().await.unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    assert!(list.iter().all(|e| e.collections.is_empty()), "{list:?}");
}
