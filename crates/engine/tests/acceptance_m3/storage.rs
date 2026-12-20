//! AC-01 (file layout D1, deterministic round-trip, unknown keys, format version,
//! read-only, atomic writes, `local.yaml`, broken env file) and AC-14.d (`.gitignore`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use proptest::prelude::*;
use sendrook_model::{Item, LocalState, WindowLocalState, Workspace};
use sendrook_workspace::{FileIndex, fail_after_writes, open, save};

use crate::m3::common::{
    Fx, collection, environment, files, find_file, key_pos, kv, kv_rows, request, save_workspace,
    text, var, var_prompt, var_rows, workspace, workspace_v, write_file, yaml,
};

/// Collection "Users" (vars + headers) → folder "Auth" (vars + headers) → request "Login".
fn full_workspace() -> Workspace {
    let mut auth = crate::m3::common::folder(
        "Auth",
        vec![Item::Request(request("Login", "GET", "http://h/login"))],
    );
    auth.variables = vec![var("scope", "inner")];
    auth.headers = vec![kv("X-Trace", "f")];
    let mut users = collection("Users", vec![Item::Folder(auth)]);
    users.variables = vec![var("tenant", "acme")];
    users.headers = vec![kv("X-Tenant", "{{tenant}}")];
    let mut ws = workspace(vec![users]);
    ws.variables = vec![var("base", "http://h")];
    ws.environments = vec![environment(
        "Dev",
        vec![var("host", "dev.local"), var_prompt("otp", "000")],
    )];
    ws
}

#[test]
fn ac01_a_globals_container_vars_and_headers_land_in_their_files() {
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &full_workspace());

    let manifest = dir.path().join("sendrook.yaml");
    let m = yaml(&manifest);
    assert_eq!(m["variables"][0]["key"], "base");
    assert_eq!(m["variables"][0]["value"], "http://h");
    let mt = text(&manifest);
    if mt.contains("\norder:") {
        assert!(key_pos(&mt, "variables:") < key_pos(&mt, "order:"), "{mt}");
    }

    let col = find_file(dir.path(), "_collection.yaml");
    let c = yaml(&col);
    assert_eq!(c["variables"][0]["key"], "tenant");
    assert_eq!(c["headers"][0]["key"], "X-Tenant");
    assert_eq!(c["headers"][0]["value"], "{{tenant}}");
    let ct = text(&col);
    assert!(
        key_pos(&ct, "variables:") < key_pos(&ct, "headers:"),
        "{ct}"
    );
    if ct.contains("\norder:") {
        assert!(key_pos(&ct, "headers:") < key_pos(&ct, "order:"), "{ct}");
    }

    let fol = find_file(dir.path(), "_folder.yaml");
    let f = yaml(&fol);
    assert_eq!(f["variables"][0]["key"], "scope");
    assert_eq!(f["headers"][0]["key"], "X-Trace");
    let ft = text(&fol);
    assert!(
        key_pos(&ft, "variables:") < key_pos(&ft, "headers:"),
        "{ft}"
    );
}

#[test]
fn ac01_b_variable_row_key_order_and_defaults() {
    let mut row = var_prompt("otp", "000");
    row.enabled = false;
    row.description = Some("one-time".into());
    let yaml_text = sendrook_model::to_yaml(&row).unwrap();
    let keys: Vec<&str> = yaml_text
        .lines()
        .filter_map(|l| l.split_once(':').map(|(k, _)| k.trim()))
        .collect();
    assert_eq!(
        keys,
        ["key", "value", "enabled", "prompt", "description"],
        "{yaml_text}"
    );

    let plain = sendrook_model::to_yaml(&var("a", "b")).unwrap();
    assert!(
        !plain.contains("enabled"),
        "enabled only when false: {plain}"
    );
    assert!(!plain.contains("prompt"), "prompt only when true: {plain}");
    assert!(!plain.contains("description"), "{plain}");

    let read: sendrook_model::Variable = sendrook_model::from_yaml("key: a\nvalue: b\n").unwrap();
    assert!(read.enabled, "missing enabled reads as true");
    assert!(!read.prompt, "missing prompt reads as false");
    assert_eq!(read.description, None);

    // Written into an env file, the same order holds.
    let dir = tempfile::tempdir().unwrap();
    let mut ws = workspace(vec![]);
    ws.environments = vec![environment("Dev", vec![row])];
    save_workspace(dir.path(), &ws);
    let env = text(&dir.path().join("environments/dev.env.yaml"));
    let at = |k: &str| env.find(k).unwrap_or_else(|| panic!("{k} missing: {env}"));
    assert!(at("key:") < at("value:"));
    assert!(at("value:") < at("enabled: false"));
    assert!(at("enabled: false") < at("prompt: true"));
    assert!(at("prompt: true") < at("description:"));
}

#[tokio::test]
async fn ac01_c_env_file_named_by_slug_with_suffix_and_renamed_with_env() {
    let fx = Fx::open(&workspace(vec![])).await;
    let rev = fx.revision().await;
    let snap = fx
        .engine
        .create_environment("Dev".into(), rev)
        .await
        .unwrap();
    let dev = snap
        .environments
        .iter()
        .find(|e| e.name == "Dev")
        .unwrap()
        .clone();
    let path = fx.path("environments/dev.env.yaml");
    assert!(path.is_file());

    let mut with_vars = dev.clone();
    with_vars.variables = vec![var("host", "h")];
    fx.engine
        .save_environment(with_vars, snap.revision)
        .await
        .unwrap();
    let t = text(&path);
    assert!(key_pos(&t, "id:") < key_pos(&t, "name:"), "{t}");
    assert!(key_pos(&t, "name:") < key_pos(&t, "variables:"), "{t}");
    assert_eq!(yaml(&path)["id"], dev.id.to_string());

    let snap = fx
        .engine
        .create_environment("Dev!".into(), fx.revision().await)
        .await
        .unwrap();
    assert!(fx.path("environments/dev-2.env.yaml").is_file());
    let current = snap
        .environments
        .iter()
        .find(|e| e.id == dev.id)
        .unwrap()
        .clone();

    let mut renamed = current;
    renamed.name = "Staging".into();
    fx.engine
        .save_environment(renamed, snap.revision)
        .await
        .unwrap();
    let staging = fx.path("environments/staging.env.yaml");
    assert!(staging.is_file());
    assert!(!path.exists(), "old file removed on rename");
    assert_eq!(yaml(&staging)["id"], dev.id.to_string(), "id unchanged");
    assert_eq!(yaml(&staging)["name"], "Staging");
}

#[test]
fn ac01_d_open_then_save_changes_no_byte() {
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &full_workspace());
    let before = files(dir.path());
    assert!(before.keys().any(|k| k.ends_with(".env.yaml")));
    assert!(before.keys().any(|k| k.ends_with("_collection.yaml")));
    assert!(before.keys().any(|k| k.ends_with("_folder.yaml")));
    let mut opened = open(dir.path()).unwrap();
    save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();
    assert_eq!(files(dir.path()), before);
}

fn arb_var() -> impl Strategy<Value = sendrook_model::Variable> {
    (
        "[a-z][a-z0-9_]{0,6}",
        "[ -~]{0,12}",
        any::<bool>(),
        any::<bool>(),
        proptest::option::of("[a-zA-Z ]{1,10}"),
    )
        .prop_map(|(k, v, enabled, prompt, description)| {
            let mut row = var(&k, &v);
            row.enabled = enabled;
            row.prompt = prompt;
            row.description = description;
            row
        })
}

fn arb_kv() -> impl Strategy<Value = sendrook_model::KeyValue> {
    ("X-[A-Za-z]{1,6}", "[ -~]{0,12}", any::<bool>()).prop_map(|(k, v, enabled)| {
        let mut row = kv(&k, &v);
        row.enabled = enabled;
        row
    })
}

/// `(variables, headers)` of one container.
type Container = (Vec<crate::m3::common::Row>, Vec<(String, String, bool)>);
/// Globals, containers in tree order, environments by name.
type M3Parts = (
    Vec<crate::m3::common::Row>,
    Vec<Container>,
    BTreeMap<String, Vec<crate::m3::common::Row>>,
);

/// Projection of the M3 parts of a workspace, environments by name.
fn m3_parts(ws: &Workspace) -> M3Parts {
    let containers = ws
        .collections
        .iter()
        .flat_map(|c| {
            let mut out = vec![(var_rows(&c.variables), kv_rows(&c.headers))];
            for item in &c.items {
                if let Item::Folder(f) = item {
                    out.push((var_rows(&f.variables), kv_rows(&f.headers)));
                }
            }
            out
        })
        .collect();
    let envs = ws
        .environments
        .iter()
        .map(|e| (format!("{}#{}", e.name, e.id), var_rows(&e.variables)))
        .collect();
    (var_rows(&ws.variables), containers, envs)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn ac01_d_proptest_save_load_equal_and_second_save_stable(
        globals in proptest::collection::vec(arb_var(), 0..4),
        col_vars in proptest::collection::vec(arb_var(), 0..4),
        col_headers in proptest::collection::vec(arb_kv(), 0..4),
        fol_vars in proptest::collection::vec(arb_var(), 0..3),
        fol_headers in proptest::collection::vec(arb_kv(), 0..3),
        env_names in proptest::collection::btree_set("[A-Z][a-z]{1,6}", 0..3),
        env_vars in proptest::collection::vec(arb_var(), 0..4),
    ) {
        let mut f = crate::m3::common::folder("F", vec![Item::Request(request("R", "GET", "http://h/"))]);
        f.variables = fol_vars;
        f.headers = fol_headers;
        let mut c = collection("C", vec![Item::Folder(f)]);
        c.variables = col_vars;
        c.headers = col_headers;
        let mut ws = workspace(vec![c]);
        ws.variables = globals;
        ws.environments = env_names
            .iter()
            .map(|n| environment(n, env_vars.clone()))
            .collect();

        let dir = tempfile::tempdir().unwrap();
        let mut index = FileIndex::default();
        save(&ws, dir.path(), &mut index).unwrap();
        let first = files(dir.path());
        let mut opened = open(dir.path()).unwrap();
        prop_assert_eq!(m3_parts(&opened.workspace), m3_parts(&ws));
        save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();
        prop_assert_eq!(files(dir.path()), first);
    }
}

#[test]
fn ac01_e_unknown_keys_survive_edits() {
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &full_workspace());
    let env = dir.path().join("environments/dev.env.yaml");
    let t = text(&env);
    let t = format!(
        "x-top: 1\n{}",
        t.replacen("value: dev.local", "value: dev.local\n  x-row: 2", 1)
    );
    fs::write(&env, t).unwrap();
    let col = find_file(dir.path(), "_collection.yaml");
    let ct = text(&col).replacen("value: '{{tenant}}'", "value: '{{tenant}}'\n  x-h: 4", 1);
    let ct = ct.replacen(
        "value: \"{{tenant}}\"",
        "value: \"{{tenant}}\"\n  x-h: 4",
        1,
    );
    fs::write(&col, format!("{ct}x-col: 3\n")).unwrap();
    let before_col = yaml(&col);
    assert_eq!(before_col["x-col"], 3);
    assert_eq!(
        before_col["headers"][0]["x-h"],
        4,
        "fixture edit applied: {}",
        text(&col)
    );
    assert_eq!(
        yaml(&env)["variables"][0]["x-row"],
        2,
        "fixture edit applied"
    );

    let mut opened = open(dir.path()).unwrap();
    opened.workspace.variables.push(var("other", "x"));
    opened.workspace.environments[0]
        .variables
        .push(var("added", "y"));
    save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();

    let e = yaml(&env);
    assert_eq!(e["x-top"], 1);
    assert_eq!(e["variables"][0]["x-row"], 2);
    let c = yaml(&col);
    assert_eq!(c["x-col"], 3);
    assert_eq!(c["headers"][0]["x-h"], 4);
}

fn manifest_version(dir: &Path) -> u64 {
    yaml(&dir.join("sendrook.yaml"))["format_version"]
        .as_u64()
        .unwrap()
}

/// Saves the reopened workspace after `edit`.
fn reopen_edit_save(dir: &Path, edit: impl FnOnce(&mut Workspace)) {
    let mut opened = open(dir).unwrap();
    edit(&mut opened.workspace);
    save(&opened.workspace, dir, &mut opened.file_index).unwrap();
}

fn plain(version: u32) -> Workspace {
    let f = crate::m3::common::folder("F", vec![Item::Request(request("R", "GET", "http://h/"))]);
    workspace_v(version, vec![collection("C", vec![Item::Folder(f)])])
}

fn folder_mut(ws: &mut Workspace) -> &mut sendrook_model::Folder {
    match &mut ws.collections[0].items[0] {
        Item::Folder(f) => f,
        Item::Request(_) => unreachable!(),
    }
}

#[test]
fn ac01_f_format_version_rises_to_3_only_with_m3_fields_and_never_drops() {
    for old in [1u32, 2] {
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &plain(old));
        assert_eq!(manifest_version(dir.path()), old as u64);
        reopen_edit_save(dir.path(), |_| {});
        assert_eq!(
            manifest_version(dir.path()),
            old as u64,
            "no M3 field keeps v{old}"
        );
    }

    type Edit = fn(&mut Workspace);
    let firsts: [(&str, Edit); 5] = [
        ("global", |ws| ws.variables.push(var("a", "1"))),
        ("collection var", |ws| {
            ws.collections[0].variables.push(var("a", "1"))
        }),
        ("folder var", |ws| {
            folder_mut(ws).variables.push(var("a", "1"))
        }),
        ("container header", |ws| {
            ws.collections[0].headers.push(kv("X-A", "1"))
        }),
        ("env file", |ws| {
            ws.environments.push(environment("Dev", vec![]))
        }),
    ];
    for (what, edit) in firsts {
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &plain(2));
        reopen_edit_save(dir.path(), edit);
        assert_eq!(manifest_version(dir.path()), 3, "{what}");
        reopen_edit_save(dir.path(), |ws| {
            ws.variables.clear();
            ws.environments.clear();
            ws.collections[0].variables.clear();
            ws.collections[0].headers.clear();
            folder_mut(ws).variables.clear();
            folder_mut(ws).headers.clear();
        });
        assert_eq!(manifest_version(dir.path()), 3, "{what}: never lowered");
    }
}

fn bump_to_v4(dir: &Path) {
    let manifest = dir.join("sendrook.yaml");
    let t: String = text(&manifest)
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!(
                    "format_version: {}",
                    sendrook_model::CURRENT_FORMAT_VERSION + 1
                )
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&manifest, format!("{t}\n")).unwrap();
}

#[tokio::test]
async fn ac01_g_format_4_opens_read_only_and_refuses_var_writes() {
    let mut ws = full_workspace();
    let env = ws.environments[0].clone();
    let col_id = ws.collections[0].id;
    ws.format_version = 3;
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    bump_to_v4(dir.path());
    let before = files(dir.path());

    let engine = crate::m3::common::engine();
    let snap = engine.open_workspace(dir.path()).await.unwrap();
    assert!(
        snap.warnings
            .iter()
            .any(|w| w.code == "workspace.format_too_new"),
        "{:?}",
        snap.warnings
    );
    let rev = engine.environments().await.unwrap().revision;
    let mut renamed = env.clone();
    renamed.name = "Other".into();
    let results = [
        crate::m3::common::err_code(engine.create_environment("New".into(), rev).await),
        crate::m3::common::err_code(engine.save_environment(renamed, rev).await),
        crate::m3::common::err_code(engine.delete_environment(env.id, rev).await),
        crate::m3::common::err_code(engine.set_globals(vec![var("x", "1")], rev).await),
        crate::m3::common::err_code(
            engine
                .set_item_config(col_id, vec![], vec![], Default::default(), rev)
                .await,
        ),
    ];
    for code in results {
        assert_eq!(code, "workspace.read_only");
    }
    assert_eq!(files(dir.path()), before, "nothing written");
}

#[test]
fn ac01_h_interrupted_saves_keep_old_bytes_and_leave_no_temp_files() {
    let mut failed = 0;
    for n in 0..200 {
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), &full_workspace());
        let old = files(dir.path());
        let mut opened = open(dir.path()).unwrap();
        let ws = &mut opened.workspace;
        ws.variables.push(var("g2", "2"));
        ws.collections[0].variables.push(var("c2", "2"));
        folder_mut(ws).headers.push(kv("X-New", "1"));
        ws.environments[0].name = "Staging".into();
        ws.environments[0].variables.push(var("e2", "2"));
        let target = opened.workspace.clone();

        // Bytes a completed save produces for the same model.
        let reference = tempfile::tempdir().unwrap();
        save(&target, reference.path(), &mut FileIndex::default()).unwrap();
        let new = files(reference.path());

        fail_after_writes(Some(n));
        let result = save(&opened.workspace, dir.path(), &mut opened.file_index);
        fail_after_writes(None);

        let after = files(dir.path());
        let known: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        for (path, bytes) in &after {
            assert!(known.contains(path), "fault after {n}: stray file {path}");
            let whole = old.get(path) == Some(bytes) || new.get(path) == Some(bytes);
            assert!(whole, "fault after {n}: {path} is neither old nor new");
        }
        match result {
            Err(e) => {
                assert_eq!(e.code(), "workspace.io", "fault after {n}");
                failed += 1;
                // Every file the save did not get to keeps its old bytes.
                for (path, bytes) in &old {
                    if let Some(now) = after.get(path) {
                        assert!(now == bytes || new.get(path) == Some(now), "{path}");
                    }
                }
            }
            Ok(()) => {
                assert!(failed > 0, "the first write did not fail");
                return;
            }
        }
    }
    panic!("save never completed within 200 writes");
}

#[tokio::test]
async fn ac01_i_active_env_is_workspace_level_and_survives_window_writes() {
    let ws = full_workspace();
    let dev = ws.environments[0].id;
    let fx = Fx::open(&ws).await;
    fx.select(dev).await;
    let local = fx.path(".sendrook/local.yaml");
    assert_eq!(yaml(&local)["active_env"], dev.to_string());

    fx.engine
        .set_window_local("main", WindowLocalState::default())
        .await
        .unwrap();
    assert_eq!(
        yaml(&local)["active_env"],
        dev.to_string(),
        "{}",
        text(&local)
    );
    let state: LocalState = sendrook_workspace::read_local(fx.root()).unwrap();
    assert_eq!(state.active_env, Some(dev));
}

#[test]
fn ac01_j_broken_env_file_is_a_warning_others_still_load() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = workspace(vec![]);
    ws.environments = vec![
        environment("Dev", vec![var("a", "1")]),
        environment("Prod", vec![var("a", "2")]),
    ];
    save_workspace(dir.path(), &ws);
    write_file(
        &dir.path().join("environments/bad.env.yaml"),
        b"id: [unclosed\nname: Bad\nvariables:\n  - key: x\n",
    );
    let opened = open(dir.path()).unwrap();
    let names: BTreeSet<String> = opened
        .workspace
        .environments
        .iter()
        .map(|e| e.name.clone())
        .collect();
    assert_eq!(
        names,
        BTreeSet::from(["Dev".to_string(), "Prod".to_string()])
    );
    let parse = opened
        .warnings
        .iter()
        .find(|w| w.code == "workspace.parse")
        .unwrap_or_else(|| panic!("no workspace.parse warning: {:?}", opened.warnings));
    assert!(
        parse
            .args
            .get("path")
            .is_some_and(|p| p.contains("bad.env.yaml")),
        "{parse:?}"
    );
    assert!(
        parse
            .args
            .get("line")
            .is_some_and(|l| l.parse::<u32>().is_ok()),
        "{parse:?}"
    );
}

fn gitignore_count(dir: &Path, line: &str) -> usize {
    text(&dir.join(".gitignore"))
        .lines()
        .filter(|l| l.trim() == line)
        .count()
}

#[test]
fn ac14_d_gitignore_lists_sendrook_dir_and_dotenv_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut opened = sendrook_workspace::create(dir.path(), "W").unwrap();
    assert_eq!(gitignore_count(dir.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(dir.path(), ".env"), 1);
    for _ in 0..3 {
        save(&opened.workspace, dir.path(), &mut opened.file_index).unwrap();
    }
    assert_eq!(gitignore_count(dir.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(dir.path(), ".env"), 1);

    // An older workspace whose .gitignore only has `.sendrook/` gains `.env` once.
    let old = tempfile::tempdir().unwrap();
    save_workspace(old.path(), &plain(2));
    fs::write(old.path().join(".gitignore"), ".sendrook/\n").unwrap();
    reopen_edit_save(old.path(), |_| {});
    reopen_edit_save(old.path(), |_| {});
    assert_eq!(gitignore_count(old.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(old.path(), ".env"), 1);
}
