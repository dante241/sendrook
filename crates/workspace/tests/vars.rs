//! M3 storage: global/collection/folder variables, container headers and
//! `environments/<slug>.env.yaml` (D1), format version 3, `.gitignore` `.env`.

use crate::common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use common::{changed, collection, folder, req_item, snapshot};
use proptest::prelude::*;
use sendrook_model::{
    Environment, Extra, Id, Item, KeyValue, LocalState, RequestSettings, Variable,
    WindowLocalState, Workspace,
};
#[cfg(feature = "fault-injection")]
use sendrook_workspace::{FileIndex, fail_after_writes};
use sendrook_workspace::{Opened, create, open, read_local, save};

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

fn yaml(path: &Path) -> serde_json::Value {
    sendrook_model::from_yaml(&text(path)).unwrap()
}

/// Byte offset of top-level/row key `key:` (line start, any indent).
fn pos(t: &str, key: &str) -> usize {
    t.lines()
        .scan(0usize, |at, l| {
            let start = *at;
            *at += l.len() + 1;
            Some((start, l))
        })
        .find(|(_, l)| l.trim_start().trim_start_matches("- ").starts_with(key))
        .map(|(s, _)| s)
        .unwrap_or_else(|| panic!("{key} missing:\n{t}"))
}

fn reopen(dir: &Path) -> Opened {
    open(dir).unwrap_or_else(|e| panic!("open: {e}"))
}

fn resave(o: &mut Opened, dir: &Path) {
    save(&o.workspace, dir, &mut o.file_index).unwrap();
}

/// Reopen, edit, save.
fn edit(dir: &Path, f: impl FnOnce(&mut Workspace)) {
    let mut o = reopen(dir);
    f(&mut o.workspace);
    resave(&mut o, dir);
}

fn timeout(ms: u64) -> RequestSettings {
    RequestSettings {
        timeout_ms: Some(ms),
        ..Default::default()
    }
}

/// "Demo" (settings + global var) → collection "Users" (settings, vars, headers,
/// description) → folder "Auth" (vars, headers) → request "Login"; env "Dev".
fn full(dir: &Path) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    let mut auth = folder("Auth", vec![req_item("Login")]);
    auth.settings = timeout(5);
    auth.description = "auth docs".into();
    auth.variables = vec![var("scope", "inner")];
    auth.headers = vec![KeyValue::new("X-Trace", "f")];
    let mut users = collection("Users", vec![Item::Folder(auth)]);
    users.settings = timeout(7);
    users.description = "users docs".into();
    users.variables = vec![var("tenant", "acme")];
    users.headers = vec![KeyValue::new("X-Tenant", "{{tenant}}")];
    let ws = &mut o.workspace;
    ws.settings = timeout(9);
    ws.collections = vec![users];
    ws.variables = vec![var("base", "http://h")];
    ws.environments = vec![env("Dev", vec![var("host", "dev.local")])];
    resave(&mut o, dir);
    o
}

fn manifest_version(dir: &Path) -> u64 {
    yaml(&dir.join("sendrook.yaml"))["format_version"]
        .as_u64()
        .unwrap()
}

fn set_manifest_version(dir: &Path, v: u32) {
    let p = dir.join("sendrook.yaml");
    let t: Vec<String> = text(&p)
        .lines()
        .map(|l| {
            if l.starts_with("format_version:") {
                format!("format_version: {v}")
            } else {
                l.to_string()
            }
        })
        .collect();
    fs::write(&p, t.join("\n") + "\n").unwrap();
}

/// AC-01.a: each scope lands in its file, keys in the D1 order.
#[test]
fn ac01_a_vars_and_headers_land_in_their_files_in_key_order() {
    let dir = tempfile::tempdir().unwrap();
    full(dir.path());

    let m = dir.path().join("sendrook.yaml");
    assert_eq!(yaml(&m)["variables"][0]["key"], "base");
    assert_eq!(yaml(&m)["variables"][0]["value"], "http://h");
    let mt = text(&m);
    assert!(pos(&mt, "settings:") < pos(&mt, "variables:"), "{mt}");
    assert!(pos(&mt, "variables:") < pos(&mt, "order:"), "{mt}");

    let c = dir.path().join("collections/users/_collection.yaml");
    assert_eq!(yaml(&c)["variables"][0]["key"], "tenant");
    assert_eq!(yaml(&c)["variables"][0]["value"], "acme");
    assert_eq!(yaml(&c)["headers"][0]["key"], "X-Tenant");
    assert_eq!(yaml(&c)["headers"][0]["value"], "{{tenant}}");
    let ct = text(&c);
    assert!(pos(&ct, "settings:") < pos(&ct, "variables:"), "{ct}");
    assert!(pos(&ct, "variables:") < pos(&ct, "headers:"), "{ct}");
    assert!(pos(&ct, "headers:") < pos(&ct, "description:"), "{ct}");
    assert!(pos(&ct, "headers:") < pos(&ct, "order:"), "{ct}");

    let f = dir.path().join("collections/users/auth/_folder.yaml");
    assert_eq!(yaml(&f)["variables"][0]["key"], "scope");
    assert_eq!(yaml(&f)["headers"][0]["key"], "X-Trace");
    let ft = text(&f);
    assert!(pos(&ft, "settings:") < pos(&ft, "variables:"), "{ft}");
    assert!(pos(&ft, "variables:") < pos(&ft, "headers:"), "{ft}");
    assert!(pos(&ft, "headers:") < pos(&ft, "description:"), "{ft}");
    assert!(pos(&ft, "headers:") < pos(&ft, "order:"), "{ft}");

    let o = reopen(dir.path());
    let ws = &o.workspace;
    assert_eq!(ws.variables, vec![var("base", "http://h")]);
    assert_eq!(ws.collections[0].variables, vec![var("tenant", "acme")]);
    assert_eq!(
        ws.collections[0].headers,
        vec![KeyValue::new("X-Tenant", "{{tenant}}")]
    );
    let Item::Folder(auth) = &ws.collections[0].items[0] else {
        panic!("folder Auth expected");
    };
    assert_eq!(auth.variables, vec![var("scope", "inner")]);
    assert_eq!(auth.headers, vec![KeyValue::new("X-Trace", "f")]);
}

/// AC-01.b (file): row keys `key`, `value`, `enabled`, `prompt`, `description`;
/// defaults only when non-default; missing `enabled`/`prompt` read as true/false.
#[test]
fn ac01_b_variable_rows_in_files_keep_key_order_and_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Demo").unwrap();
    let mut row = var("otp", "000");
    row.enabled = false;
    row.prompt = true;
    row.description = Some("one-time".into());
    o.workspace.variables = vec![var("plain", "p"), row.clone()];
    o.workspace.environments = vec![env("Dev", vec![row.clone()])];
    resave(&mut o, dir.path());

    for file in ["sendrook.yaml", "environments/dev.env.yaml"] {
        let t = text(&dir.path().join(file));
        let row = &t[t.find("key: otp").unwrap_or_else(|| panic!("{file}:\n{t}"))..];
        let at = |k: &str| {
            row.find(k)
                .unwrap_or_else(|| panic!("{k} missing in {file}:\n{t}"))
        };
        assert!(at("value:") < at("enabled: false"), "{t}");
        assert!(at("enabled: false") < at("prompt: true"), "{t}");
        assert!(at("prompt: true") < at("description: one-time"), "{t}");
    }
    let m = yaml(&dir.path().join("sendrook.yaml"));
    let plain = m["variables"][0].as_object().unwrap();
    let keys: BTreeSet<&str> = plain.keys().map(String::as_str).collect();
    assert_eq!(keys, BTreeSet::from(["key", "value"]), "{plain:?}");

    let o = reopen(dir.path());
    assert_eq!(o.workspace.variables[1], row);
    assert_eq!(o.workspace.environments[0].variables, vec![row]);

    // Hand-written rows without `enabled`/`prompt`.
    fs::write(
        dir.path().join("environments/dev.env.yaml"),
        format!(
            "id: {}\nname: Dev\nvariables:\n- key: a\n  value: b\n",
            o.workspace.environments[0].id
        ),
    )
    .unwrap();
    let v = &reopen(dir.path()).workspace.environments[0].variables[0];
    assert!(v.enabled);
    assert!(!v.prompt);
}

/// AC-01.c + contract: env file by slug with `-2`, keys `id`, `name`, `variables`;
/// rename moves the file and keeps the id.
#[test]
fn ac01_c_env_file_slug_suffix_and_rename() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Demo").unwrap();
    let dev = env("Dev", vec![var("host", "dev.local")]);
    let dev_id = dev.id;
    o.workspace.environments = vec![dev];
    resave(&mut o, dir.path());

    let p = dir.path().join("environments/dev.env.yaml");
    let t = text(&p);
    assert!(pos(&t, "id:") < pos(&t, "name:"), "{t}");
    assert!(pos(&t, "name:") < pos(&t, "variables:"), "{t}");
    assert_eq!(yaml(&p)["id"], dev_id.to_string());
    assert_eq!(yaml(&p)["name"], "Dev");
    assert_eq!(yaml(&p)["variables"][0]["key"], "host");

    o.workspace.environments.push(env("Dev!", vec![]));
    resave(&mut o, dir.path());
    let p2 = dir.path().join("environments/dev-2.env.yaml");
    assert_eq!(yaml(&p2)["name"], "Dev!");
    assert_eq!(text(&p), t, "existing env file untouched");

    o.workspace.environments[0].name = "Staging".into();
    resave(&mut o, dir.path());
    let s = dir.path().join("environments/staging.env.yaml");
    assert!(!p.exists(), "old file gone after rename");
    assert_eq!(yaml(&s)["id"], dev_id.to_string());
    assert_eq!(yaml(&s)["name"], "Staging");

    let r = reopen(dir.path());
    let names: Vec<(&str, Id)> = r
        .workspace
        .environments
        .iter()
        .map(|e| (e.name.as_str(), e.id))
        .collect();
    assert!(names.contains(&("Staging", dev_id)), "{names:?}");
}

/// Contract: `open` returns environments sorted by file name.
#[test]
fn environments_load_sorted_by_file_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Demo").unwrap();
    o.workspace.environments = vec![
        env("Zeta", vec![]),
        env("Beta", vec![]),
        env("Alpha", vec![]),
    ];
    resave(&mut o, dir.path());
    let names: Vec<String> = reopen(dir.path())
        .workspace
        .environments
        .into_iter()
        .map(|e| e.name)
        .collect();
    assert_eq!(names, ["Alpha", "Beta", "Zeta"]);
}

/// Contract: save deletes env files it owns that left the model; never others.
#[test]
fn removed_env_file_is_deleted_but_unowned_files_stay() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Demo").unwrap();
    o.workspace.environments = vec![env("Dev", vec![]), env("Prod", vec![])];
    resave(&mut o, dir.path());
    let mut o = reopen(dir.path());

    // Appears after open: not owned by this index.
    let hand = env("Hand", vec![]);
    let hand_path = dir.path().join("environments/hand.env.yaml");
    fs::write(&hand_path, sendrook_model::to_yaml(&hand).unwrap()).unwrap();
    let notes = dir.path().join("environments/notes.txt");
    fs::write(&notes, "keep me\n").unwrap();

    o.workspace.environments.retain(|e| e.name != "Dev");
    resave(&mut o, dir.path());
    assert!(!dir.path().join("environments/dev.env.yaml").exists());
    assert!(dir.path().join("environments/prod.env.yaml").is_file());
    assert!(hand_path.is_file(), "unowned env file kept");
    assert!(notes.is_file(), "unknown file kept");

    let mut names: Vec<String> = reopen(dir.path())
        .workspace
        .environments
        .into_iter()
        .map(|e| e.name)
        .collect();
    names.sort();
    assert_eq!(names, ["Hand", "Prod"]);
}

/// AC-01.d: open → save without edits changes no byte, env files included.
#[test]
fn ac01_d_open_then_save_is_byte_identical() {
    let dir = tempfile::tempdir().unwrap();
    full(dir.path());
    let before = snapshot(dir.path());
    assert!(
        before.contains_key("environments/dev.env.yaml"),
        "{:?}",
        before.keys()
    );
    let mut o = reopen(dir.path());
    assert_eq!(o.workspace.environments.len(), 1);
    resave(&mut o, dir.path());
    assert_eq!(
        changed(&before, &snapshot(dir.path())),
        Vec::<String>::new()
    );
}

fn arb_var() -> impl Strategy<Value = Variable> {
    (
        "[a-zA-Z_][a-zA-Z0-9_.]{0,8}",
        "\\PC{0,12}",
        any::<bool>(),
        any::<bool>(),
        prop::option::of("[a-z ]{1,8}"),
    )
        .prop_map(|(key, value, enabled, prompt, description)| Variable {
            key,
            value,
            enabled,
            prompt,
            secret: false,
            description,
            extra: Extra::new(),
        })
}

fn arb_kv() -> impl Strategy<Value = KeyValue> {
    ("[A-Za-z-]{1,8}", "\\PC{0,12}", any::<bool>()).prop_map(|(k, v, enabled)| {
        let mut kv = KeyValue::new(k, v);
        kv.enabled = enabled;
        kv
    })
}

fn vars() -> impl Strategy<Value = Vec<Variable>> {
    prop::collection::vec(arb_var(), 0..3)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// AC-01.d: random vars/headers/envs → save → load equal; second save stable.
    #[test]
    fn ac01_d_proptest_vars_headers_envs_round_trip(
        global in vars(),
        cvars in vars(),
        cheaders in prop::collection::vec(arb_kv(), 0..3),
        fvars in vars(),
        fheaders in prop::collection::vec(arb_kv(), 0..3),
        envs in prop::collection::vec(("\\PC{0,10}", vars()), 0..4),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let mut o = create(dir.path(), "P").unwrap();
        let mut f = folder("F", vec![req_item("R")]);
        f.variables = fvars;
        f.headers = fheaders;
        let mut c = collection("C", vec![Item::Folder(f)]);
        c.variables = cvars;
        c.headers = cheaders;
        o.workspace.collections = vec![c];
        o.workspace.variables = global;
        o.workspace.environments = envs.into_iter().map(|(n, v)| env(&n, v)).collect();
        resave(&mut o, dir.path());
        let first = snapshot(dir.path());

        let mut r = reopen(dir.path());
        let by_id = |ws: &Workspace| -> BTreeMap<Id, Environment> {
            ws.environments.iter().map(|e| (e.id, e.clone())).collect()
        };
        prop_assert_eq!(by_id(&r.workspace), by_id(&o.workspace));
        let mut loaded = r.workspace.clone();
        loaded.environments = vec![];
        let mut want = o.workspace.clone();
        want.environments = vec![];
        want.format_version = loaded.format_version;
        prop_assert_eq!(loaded, want);

        resave(&mut r, dir.path());
        prop_assert_eq!(changed(&first, &snapshot(dir.path())), Vec::<String>::new());
    }
}

/// AC-01.e: unknown keys in env file top, env var row, container header row and
/// `_collection.yaml` survive editing other variables.
#[test]
fn ac01_e_unknown_keys_survive_edits() {
    let dir = tempfile::tempdir().unwrap();
    full(dir.path());
    let e = dir.path().join("environments/dev.env.yaml");
    let et = text(&e);
    let et = format!(
        "x-top: 1\n{}",
        et.replacen("value: dev.local", "value: dev.local\n  x-row: 2", 1)
    );
    fs::write(&e, et).unwrap();
    assert_eq!(yaml(&e)["variables"][0]["x-row"], 2, "fixture applied");
    let c = dir.path().join("collections/users/_collection.yaml");
    let ct = text(&c);
    let ct = ct
        .replacen("value: '{{tenant}}'", "value: '{{tenant}}'\n  x-h: 4", 1)
        .replacen(
            "value: \"{{tenant}}\"",
            "value: \"{{tenant}}\"\n  x-h: 4",
            1,
        );
    fs::write(&c, format!("{ct}x-col: 3\n")).unwrap();
    assert_eq!(
        yaml(&c)["headers"][0]["x-h"],
        4,
        "fixture applied: {}",
        text(&c)
    );

    edit(dir.path(), |ws| {
        ws.variables.push(var("other", "x"));
        ws.collections[0].variables.push(var("c2", "y"));
        ws.environments[0].variables.push(var("added", "z"));
    });

    let ey = yaml(&e);
    assert_eq!(ey["x-top"], 1);
    assert_eq!(ey["variables"][0]["x-row"], 2);
    assert_eq!(ey["variables"][1]["key"], "added");
    let cy = yaml(&c);
    assert_eq!(cy["x-col"], 3);
    assert_eq!(cy["headers"][0]["x-h"], 4);
    assert_eq!(cy["variables"][1]["key"], "c2");
}

fn plain_v(dir: &Path, v: u32) {
    let mut o = create(dir, "Old").unwrap();
    o.workspace.collections = vec![collection(
        "C",
        vec![Item::Folder(folder("F", vec![req_item("R")]))],
    )];
    resave(&mut o, dir);
    set_manifest_version(dir, v);
}

fn folder_mut(ws: &mut Workspace) -> &mut sendrook_model::Folder {
    match &mut ws.collections[0].items[0] {
        Item::Folder(f) => f,
        Item::Request(_) => unreachable!(),
    }
}

/// AC-01.f: v1/v2 without M3 fields keep their version; the first M3 field of
/// any kind raises it to 3; removing all M3 fields never lowers it.
#[test]
fn ac01_f_format_version_rises_to_3_only_with_m3_fields() {
    type Add = fn(&mut Workspace);
    let adds: [(&str, Add); 6] = [
        ("global var", |ws| ws.variables.push(var("a", "1"))),
        ("collection var", |ws| {
            ws.collections[0].variables.push(var("a", "1"))
        }),
        ("collection header", |ws| {
            ws.collections[0].headers.push(KeyValue::new("X", "1"))
        }),
        ("folder var", |ws| {
            folder_mut(ws).variables.push(var("a", "1"))
        }),
        ("folder header", |ws| {
            folder_mut(ws).headers.push(KeyValue::new("X", "1"))
        }),
        ("env", |ws| ws.environments.push(env("Dev", vec![]))),
    ];
    for old in [1u32, 2] {
        let dir = tempfile::tempdir().unwrap();
        plain_v(dir.path(), old);
        let before = snapshot(dir.path());
        edit(dir.path(), |_| {});
        assert_eq!(manifest_version(dir.path()), old as u64);
        assert_eq!(
            changed(&before, &snapshot(dir.path())),
            Vec::<String>::new()
        );

        for (what, add) in adds {
            let dir = tempfile::tempdir().unwrap();
            plain_v(dir.path(), old);
            edit(dir.path(), add);
            assert_eq!(manifest_version(dir.path()), 3, "v{old} + {what}");
            edit(dir.path(), |ws| {
                ws.variables.clear();
                ws.environments.clear();
                ws.collections[0].variables.clear();
                ws.collections[0].headers.clear();
                folder_mut(ws).variables.clear();
                folder_mut(ws).headers.clear();
            });
            assert_eq!(
                manifest_version(dir.path()),
                3,
                "v{old} - {what}: never lowered"
            );
        }
    }
}

/// AC-01.g (storage): a manifest newer than supported opens read-only with its envs and a
/// `workspace.format_too_new` warning; every variable/env write fails and
/// writes nothing.
#[test]
fn ac01_g_format_4_opens_read_only_and_refuses_every_var_write() {
    let dir = tempfile::tempdir().unwrap();
    full(dir.path());
    set_manifest_version(dir.path(), sendrook_model::CURRENT_FORMAT_VERSION + 1);
    let before = snapshot(dir.path());
    let o = reopen(dir.path());
    assert!(o.read_only);
    assert!(
        o.warnings
            .iter()
            .any(|w| w.code == "workspace.format_too_new"),
        "{:?}",
        o.warnings
    );
    assert_eq!(o.workspace.environments.len(), 1, "envs still readable");
    assert_eq!(o.workspace.variables, vec![var("base", "http://h")]);

    type Write = fn(&mut Workspace);
    let writes: [(&str, Write); 8] = [
        ("set globals", |ws| ws.variables.push(var("x", "1"))),
        ("create env", |ws| ws.environments.push(env("New", vec![]))),
        ("rename env", |ws| ws.environments[0].name = "Other".into()),
        ("edit env vars", |ws| {
            ws.environments[0].variables.push(var("x", "1"))
        }),
        ("delete env", |ws| ws.environments.clear()),
        ("collection vars", |ws| {
            ws.collections[0].variables.push(var("x", "1"))
        }),
        ("collection headers", |ws| {
            ws.collections[0].headers.push(KeyValue::new("X", "1"))
        }),
        ("folder vars + headers", |ws| {
            folder_mut(ws).variables.push(var("x", "1"));
            folder_mut(ws).headers.push(KeyValue::new("X", "1"));
        }),
    ];
    for (what, write) in writes {
        let mut o = reopen(dir.path());
        write(&mut o.workspace);
        // The `workspace.read_only` code is asserted at engine level (acceptance_m3 storage ac01_g).
        let result = save(&o.workspace, dir.path(), &mut o.file_index);
        assert!(result.is_err(), "{what}: save must fail on v4");
        assert_eq!(
            changed(&before, &snapshot(dir.path())),
            Vec::<String>::new(),
            "{what}: nothing written"
        );
    }
}

/// AC-01.h: a save cut off at any write leaves every file whole (its old or
/// new bytes, never partial) and no file outside the old ∪ new layout (no temp file).
#[cfg(feature = "fault-injection")]
#[test]
fn ac01_h_interrupted_save_keeps_files_whole() {
    let mut failed = 0;
    for n in 0..200 {
        let dir = tempfile::tempdir().unwrap();
        full(dir.path());
        let old = snapshot(dir.path());
        let mut o = reopen(dir.path());
        let ws = &mut o.workspace;
        ws.variables.push(var("g2", "2"));
        ws.collections[0].variables.push(var("c2", "2"));
        folder_mut(ws).headers.push(KeyValue::new("X-New", "1"));
        ws.environments[0].name = "Staging".into();
        ws.environments[0].variables.push(var("e2", "2"));
        let reference = tempfile::tempdir().unwrap();
        save(&o.workspace, reference.path(), &mut FileIndex::default()).unwrap();
        let new = snapshot(reference.path());

        fail_after_writes(Some(n));
        let result = save(&o.workspace, dir.path(), &mut o.file_index);
        fail_after_writes(None);

        let after = snapshot(dir.path());
        let names: BTreeSet<&String> = after.keys().collect();
        let allowed: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
        let stray: Vec<&&String> = names.difference(&allowed).collect();
        assert!(stray.is_empty(), "fault after {n}: stray files {stray:?}");
        for (path, bytes) in &after {
            if path == ".gitignore" {
                continue;
            }
            let whole = old.get(path) == Some(bytes) || new.get(path) == Some(bytes);
            assert!(whole, "fault after {n}: {path} is neither old nor new");
        }
        match result {
            Err(_) => failed += 1,
            Ok(()) => {
                assert!(failed > 0, "the first write did not fail");
                return;
            }
        }
    }
    panic!("save never completed within 200 writes");
}

/// AC-01.i: `local.yaml` keeps `active_env` at workspace level; writing one
/// window's state (read → set `windows[key]` → write, as `set_window_local`
/// does through this crate) keeps `active_env`.
#[test]
fn ac01_i_active_env_is_workspace_level_and_survives_window_writes() {
    let dir = tempfile::tempdir().unwrap();
    let id = Id::new();
    let state = LocalState {
        file_change: None,
        reload_on_change: true,
        active_env: Some(id),
        ..Default::default()
    };
    sendrook_workspace::write_local(dir.path(), &state).unwrap();
    let t = text(&dir.path().join(".sendrook/local.yaml"));
    assert!(t.lines().any(|l| l == format!("active_env: {id}")), "{t}");
    assert_eq!(read_local(dir.path()).unwrap().active_env, Some(id));

    for key in ["main", "w2"] {
        let mut s = read_local(dir.path()).unwrap();
        s.windows.insert(key.into(), WindowLocalState::default());
        sendrook_workspace::write_local(dir.path(), &s).unwrap();
        let back = read_local(dir.path()).unwrap();
        assert_eq!(back.active_env, Some(id), "after window {key}");
        assert!(back.windows.contains_key(key));
    }
    let t = text(&dir.path().join(".sendrook/local.yaml"));
    assert!(t.lines().any(|l| l == format!("active_env: {id}")), "{t}");
}

/// AC-01.j: a broken env file is a `workspace.parse` warning with path + line;
/// the others load and a save leaves the broken file alone.
#[test]
fn ac01_j_broken_env_file_is_warning_and_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Demo").unwrap();
    o.workspace.environments = vec![env("Dev", vec![var("a", "1")]), env("Prod", vec![])];
    resave(&mut o, dir.path());
    let bad = dir.path().join("environments/bad.env.yaml");
    let bad_bytes = b"id: [unclosed\nname: Bad\nvariables:\n  - key: x\n";
    fs::write(&bad, bad_bytes).unwrap();

    let mut o = reopen(dir.path());
    let names: Vec<&str> = o
        .workspace
        .environments
        .iter()
        .map(|e| e.name.as_str())
        .collect();
    assert_eq!(names, ["Dev", "Prod"]);
    let w = o
        .warnings
        .iter()
        .find(|w| w.code == "workspace.parse")
        .unwrap_or_else(|| panic!("no workspace.parse warning: {:?}", o.warnings));
    assert!(
        w.args
            .get("path")
            .is_some_and(|p| p.contains("bad.env.yaml")),
        "{w:?}"
    );
    assert!(
        w.args
            .get("line")
            .is_some_and(|l| l.parse::<u32>().is_ok_and(|n| n > 0)),
        "{w:?}"
    );
    o.workspace.environments[0].variables.push(var("b", "2"));
    resave(&mut o, dir.path());
    assert_eq!(fs::read(&bad).unwrap(), bad_bytes, "broken file untouched");
}

fn gitignore_count(dir: &Path, line: &str) -> usize {
    text(&dir.join(".gitignore"))
        .lines()
        .filter(|l| l.trim() == line)
        .count()
}

/// AC-14.d: `.gitignore` lists `.sendrook/` and `.env` exactly once each.
#[test]
fn ac14_d_gitignore_lists_sendrook_dir_and_dotenv_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut o = create(dir.path(), "Demo").unwrap();
    assert_eq!(gitignore_count(dir.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(dir.path(), ".env"), 1);
    resave(&mut o, dir.path());
    resave(&mut o, dir.path());
    assert_eq!(gitignore_count(dir.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(dir.path(), ".env"), 1);

    // Only `.sendrook/` (older workspace): next save adds `.env` once, keeps the rest.
    fs::write(dir.path().join(".gitignore"), "node_modules/\n.sendrook/\n").unwrap();
    let mut o = reopen(dir.path());
    resave(&mut o, dir.path());
    resave(&mut o, dir.path());
    assert_eq!(gitignore_count(dir.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(dir.path(), ".env"), 1);
    assert_eq!(gitignore_count(dir.path(), "node_modules/"), 1);

    // Only `.env`: `.sendrook/` is added independently.
    fs::write(dir.path().join(".gitignore"), ".env\n").unwrap();
    resave(&mut o, dir.path());
    assert_eq!(gitignore_count(dir.path(), ".sendrook/"), 1);
    assert_eq!(gitignore_count(dir.path(), ".env"), 1);
}
