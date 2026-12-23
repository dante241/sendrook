//! Native menu bar (AC-12.a, AC-12.c, AC-12.d), built through `MenuOverride` and read
//! back as titles, item ids, labels and accelerators.
//!
//! | Clause  | Tests |
//! | AC-12.a | ac12_a_menu_bar_has_the_seven_menus_in_order, ac12_a_each_menu_has_its_items_in_order, ac12_a_custom_item_ids_are_command_ids, ac12_a_labels_come_from_menu_ftl |
//! | AC-12.c | ac12_c_accelerators_follow_menu_set_bindings, ac12_c_new_bindings_replace_the_previous_ones |
//! | AC-12.d | ac12_d_language_change_relabels_and_keeps_accelerators, ac12_d_every_menu_key_has_en_and_vi |
//! | AC-08.e | ac08_e_request_menu_has_load_test |
//! | AC-17.d | ac17_d_request_menu_has_run_folder_with_shift_mod_r |
//! | app menu: Check for Updates | ac07_b_app_menu_raw_items_in_order, ac07_b_check_for_updates_key_has_en_and_vi |
//! | update-check routed to main | ac07_h_update_check_click_goes_to_main_not_a_workspace_window, ac07_h_other_clicks_are_not_routed_to_main |
//!
//! AC-12.b (click → `menu://command` to the focused window) needs a native menu and a
//! focused window, which the mock runtime has neither of; the UI half is in
//! `app/ui/src/lib/menu-bridge.test.ts`. The mock runtime reports no window as focused and
//! records no focus change, so the tests pin only where `update-check` is sent; focusing
//! `main` after the click is checked by hand [manual].

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_app::AppOptions;
use sendrook_app::menu::{MenuEntry, MenuLabels, MenuOverride, NativeItem};
use sendrook_engine::i18n::Translator;
use serde_json::{Value, json};
use tauri::test::{
    INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets,
};
use tauri::webview::InvokeRequest;
use tauri::{Listener, Manager, WebviewWindow};

/// Ids of the menu items the app implements (the UI `CommandId`s of the contract).
const COMMAND_IDS: &[&str] = &[
    "duplicate",
    "copy-curl",
    "request-code",
    "save-example",
    "compare-previous",
    "toggle-sidebar",
    "toggle-inspector",
    "toggle-orientation",
    "toggle-console",
    "toggle-environments",
    "toggle-history",
    "toggle-assistant",
    "palette",
    "new-request",
    "new-workspace",
    "open-folder",
    "open-workspaces",
    "import-open",
    "save",
    "close-tab",
    "send",
    "cheatsheet",
    "open-settings",
    "detach-tab",
    "open-window",
    "api-design",
    "git-open",
    "extensions-open",
    "undo",
    "run-collection",
    "load-test",
    "update-check",
];

struct TestApp {
    _app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    webview: WebviewWindow<MockRuntime>,
    built: Arc<Mutex<Vec<MenuLabels>>>,
    _data: tempfile::TempDir,
}

impl TestApp {
    /// The app with the menu language set to `lang`.
    fn new(lang: &str) -> TestApp {
        let data = tempfile::tempdir().unwrap();
        let built: Arc<Mutex<Vec<MenuLabels>>> = Arc::default();
        let sink = Arc::clone(&built);
        let builder = mock_builder().manage(MenuOverride(Box::new(move |l| {
            sink.lock().unwrap().push(l)
        })));
        let options = AppOptions {
            data_dir: data.path().to_path_buf(),
            transform_worker: None,
            secret_stores: sendrook_test_support::memory_stores(),
            mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
                sendrook_storage::MemoryStore::default(),
            )),
        };
        let app = sendrook_app::build_app(builder, options)
            .build(mock_context(noop_assets()))
            .map(sendrook_app::ReleaseOnDrop)
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
            .build()
            .unwrap();
        let t = TestApp {
            _app: app,
            webview,
            built,
            _data: data,
        };
        t.set_language(lang);
        t
    }

    fn invoke(&self, cmd: &str, args: Value) -> Value {
        get_ipc_response(
            &self.webview,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: LOCAL_ORIGIN.parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|r| r.deserialize::<Value>().unwrap())
        .unwrap_or_else(|e| panic!("{cmd} failed: {e}"))
    }

    fn set_language(&self, lang: &str) {
        let snap = self.invoke("settings_get", json!({}));
        let mut s = snap["settings"].clone();
        s["language"] = json!(lang);
        self.invoke(
            "settings_set",
            json!({ "settings": s, "expectedRevision": snap["revision"] }),
        );
    }

    fn set_bindings(&self, bindings: Value) {
        self.invoke("menu_set_bindings", json!({ "bindings": bindings }));
    }

    /// The menu bar as last built.
    fn menu(&self) -> MenuLabels {
        self.built
            .lock()
            .unwrap()
            .last()
            .cloned()
            .expect("menu built")
    }
}

/// `(key, value)` of every message in `locales/<lang>/menu.ftl`.
fn ftl(lang: &str) -> Vec<(String, String)> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang)
        .join("menu.ftl");
    std::fs::read_to_string(&file)
        .unwrap()
        .lines()
        .filter_map(|line| {
            let (k, v) = line.split_once('=')?;
            Some((k.trim().to_owned(), v.trim().to_owned()))
        })
        .collect()
}

/// The text `key` of `locales/<lang>/menu.ftl` resolves to, placeables filled as the app fills them.
fn ftl_value(lang: &str, key: &str) -> String {
    assert!(
        ftl(lang).iter().any(|(k, _)| k == key),
        "{lang}/menu.ftl lacks {key}"
    );
    Translator::new(lang).message(key, &BTreeMap::new())
}

/// The resolved text of every `menu-*` message in `locales/<lang>/menu.ftl`.
fn menu_texts(lang: &str) -> BTreeSet<String> {
    let tr = Translator::new(lang);
    ftl(lang)
        .into_iter()
        .filter(|(k, _)| k.starts_with("menu-"))
        .map(|(k, _)| tr.message(&k, &BTreeMap::new()))
        .collect()
}

/// An entry as `id` (app command), `native` (OS item) or `-` (separator).
fn shape(e: &MenuEntry) -> String {
    match e {
        MenuEntry::Command { id, .. } => id.clone(),
        MenuEntry::Native { .. } => "native".to_owned(),
        MenuEntry::Separator => "-".to_owned(),
    }
}

fn label(e: &MenuEntry) -> Option<&str> {
    match e {
        MenuEntry::Command { label, .. } | MenuEntry::Native { label, .. } => Some(label),
        MenuEntry::Separator => None,
    }
}

fn commands(m: &MenuLabels) -> Vec<&MenuEntry> {
    m.menus
        .iter()
        .flat_map(|s| &s.items)
        .filter(|e| matches!(e, MenuEntry::Command { .. }))
        .collect()
}

fn accelerator(m: &MenuLabels, command: &str) -> Option<String> {
    m.menus
        .iter()
        .flat_map(|s| &s.items)
        .find_map(|e| match e {
            MenuEntry::Command {
                id, accelerator, ..
            } if id == command => Some(accelerator.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no menu item {command}"))
}

/// The Request menu has "Load Test…" (item id `load-test`, label `menu-request-load-test`), which the
/// click sends as `menu://command` `load-test`.
#[test]
fn ac08_e_request_menu_has_load_test() {
    let app = TestApp::new("en");
    let m = app.menu();
    let request = &m.menus[4];
    assert_eq!(request.title, ftl_value("en", "menu-request"));
    let item = request
        .items
        .iter()
        .find(|e| matches!(e, MenuEntry::Command { id, .. } if id == "load-test"))
        .expect("Request menu has load-test");
    assert_eq!(label(item), Some("Load Test…"));
    assert_eq!(
        label(item),
        Some(ftl_value("en", "menu-request-load-test").as_str())
    );
    app.set_language("vi");
    let vi = app.menu();
    let vi_label = vi.menus[4]
        .items
        .iter()
        .find(|e| matches!(e, MenuEntry::Command { id, .. } if id == "load-test"))
        .and_then(label)
        .expect("vi Request menu has load-test")
        .to_owned();
    assert_eq!(vi_label, ftl_value("vi", "menu-request-load-test"));
    assert!(!vi_label.trim().is_empty());
    assert!(!vi_label.contains('—'), "{vi_label:?}");
}

/// The Request menu ends with "Run Folder…" (item id `run-collection`, which the click sends as
/// `menu://command`), shown with the ⇧⌘R the UI sends through `menu_set_bindings`.
#[test]
fn ac17_d_request_menu_has_run_folder_with_shift_mod_r() {
    let app = TestApp::new("en");
    app.set_bindings(json!([
        { "command": "run-collection", "accelerator": "CmdOrCtrl+Shift+R" },
    ]));
    let m = app.menu();
    let request = &m.menus[4];
    assert_eq!(request.title, ftl_value("en", "menu-request"));
    let item = request
        .items
        .iter()
        .find(|e| matches!(e, MenuEntry::Command { id, .. } if id == "run-collection"))
        .expect("Request menu has run-collection");
    assert_eq!(label(item), Some("Run Folder…"));
    assert_eq!(
        accelerator(&m, "run-collection").as_deref(),
        Some("CmdOrCtrl+Shift+R")
    );
    app.set_language("vi");
    let vi = app.menu();
    let vi_label = vi.menus[4]
        .items
        .iter()
        .find(|e| matches!(e, MenuEntry::Command { id, .. } if id == "run-collection"))
        .and_then(label)
        .expect("vi Request menu has run-collection");
    assert_ne!(vi_label, "Run Folder…");
    assert!(!vi_label.contains('—'), "{vi_label:?}");
}

/// View › Assistant (item id `toggle-assistant`) shows the ⇧⌘A the UI sends through
/// `menu_set_bindings`, labelled from `menu.ftl` in both languages.
#[test]
fn ac22_b_view_menu_has_assistant() {
    let app = TestApp::new("en");
    app.set_bindings(json!([
        { "command": "toggle-assistant", "accelerator": "CmdOrCtrl+Shift+A" },
    ]));
    let m = app.menu();
    let view = &m.menus[3];
    assert_eq!(view.title, ftl_value("en", "menu-view"));
    let item = view
        .items
        .iter()
        .find(|e| matches!(e, MenuEntry::Command { id, .. } if id == "toggle-assistant"))
        .expect("View menu has toggle-assistant");
    assert_eq!(label(item), Some("Assistant"));
    assert_eq!(
        accelerator(&m, "toggle-assistant").as_deref(),
        Some("CmdOrCtrl+Shift+A")
    );
    app.set_language("vi");
    let vi = app.menu();
    let vi_label = vi.menus[3]
        .items
        .iter()
        .find(|e| matches!(e, MenuEntry::Command { id, .. } if id == "toggle-assistant"))
        .and_then(label)
        .expect("vi View menu has toggle-assistant")
        .to_owned();
    assert_eq!(vi_label, ftl_value("vi", "menu-view-assistant"));
    assert_ne!(vi_label, "Assistant");
    assert!(!vi_label.contains('—'), "{vi_label:?}");
}

/// The app menu, raw (separators kept): About, Check for Updates…, —, Settings…, —, Quit.
#[test]
fn ac07_b_app_menu_raw_items_in_order() {
    let app = TestApp::new("en");
    let m = app.menu();
    let items = &m.menus[0].items;
    let shapes: Vec<String> = items.iter().map(shape).collect();
    assert_eq!(
        shapes,
        [
            "native",
            "update-check",
            "-",
            "open-settings",
            "-",
            "native"
        ]
    );
    assert!(
        matches!(
            items[0],
            MenuEntry::Native {
                item: NativeItem::About,
                ..
            }
        ),
        "{:?}",
        items[0]
    );
    assert!(
        matches!(
            items[5],
            MenuEntry::Native {
                item: NativeItem::Quit,
                ..
            }
        ),
        "{:?}",
        items[5]
    );
    assert_eq!(label(&items[1]), Some("Check for Updates…"));
    assert_eq!(
        label(&items[1]),
        Some(ftl_value("en", "menu-app-check-updates").as_str())
    );
    assert_eq!(
        label(&items[3]),
        Some(ftl_value("en", "menu-app-settings").as_str())
    );
    app.set_language("vi");
    let vi = app.menu();
    assert_eq!(label(&vi.menus[0].items[1]), Some("Kiểm tra cập nhật…"));
}

#[test]
fn ac07_b_check_for_updates_key_has_en_and_vi() {
    assert_eq!(
        ftl_value("en", "menu-app-check-updates"),
        "Check for Updates…"
    );
    assert_eq!(
        ftl_value("vi", "menu-app-check-updates"),
        "Kiểm tra cập nhật…"
    );
}

/// `menu://command` payloads delivered to the listeners of window `w`.
fn command_events(w: &WebviewWindow<MockRuntime>) -> mpsc::Receiver<Value> {
    let (tx, rx) = mpsc::channel();
    w.listen(sendrook_app::menu::MENU_COMMAND_EVENT, move |e| {
        let _ = tx.send(serde_json::from_str(e.payload()).unwrap_or(Value::Null));
    });
    rx
}

/// A click on `update-check` while a `workspace-*` window is open goes to `main` only.
#[test]
fn ac07_h_update_check_click_goes_to_main_not_a_workspace_window() {
    let app = TestApp::new("en");
    let handle = app.webview.app_handle().clone();
    let workspace = tauri::WebviewWindowBuilder::new(&handle, "workspace-1", Default::default())
        .build()
        .unwrap();
    let to_main = command_events(&app.webview);
    let to_workspace = command_events(&workspace);
    sendrook_app::menu::on_menu_event(&handle, "update-check");
    let got = to_main
        .recv_timeout(Duration::from_secs(5))
        .expect("main receives menu://command");
    assert_eq!(got, json!({ "command": "update-check" }));
    std::thread::sleep(Duration::from_millis(100));
    assert!(to_main.try_recv().is_err(), "main received it once");
    assert!(
        to_workspace.try_recv().is_err(),
        "the workspace window receives nothing"
    );
}

/// Other app items keep going to the focused window only: with none focused, `main` gets nothing.
#[test]
fn ac07_h_other_clicks_are_not_routed_to_main() {
    let app = TestApp::new("en");
    let handle = app.webview.app_handle().clone();
    let to_main = command_events(&app.webview);
    sendrook_app::menu::on_menu_event(&handle, "open-settings");
    sendrook_app::menu::on_menu_event(&handle, "save");
    std::thread::sleep(Duration::from_millis(100));
    assert!(to_main.try_recv().is_err(), "main receives nothing");
}

#[test]
fn ac12_a_menu_bar_has_the_seven_menus_in_order() {
    let app = TestApp::new("en");
    let titles: Vec<String> = app.menu().menus.iter().map(|s| s.title.clone()).collect();
    assert_eq!(titles.len(), 7, "{titles:?}");
    assert!(!titles[0].is_empty(), "app menu has a title");
    let mut want = vec![titles[0].clone()];
    for key in [
        "menu-file",
        "menu-edit",
        "menu-view",
        "menu-request",
        "menu-window",
        "menu-help",
    ] {
        want.push(ftl_value("en", key));
    }
    assert_eq!(titles, want);
}

#[test]
fn ac12_a_each_menu_has_its_items_in_order() {
    let app = TestApp::new("en");
    let items: Vec<Vec<String>> = app
        .menu()
        .menus
        .iter()
        .map(|s| {
            s.items
                .iter()
                .map(shape)
                // `load-test` may sit anywhere in Request (`ac08_e`).
                .filter(|x| x != "-" && x != "load-test")
                .collect::<Vec<_>>()
        })
        .collect();
    let want: Vec<Vec<&str>> = vec![
        vec!["native", "update-check", "open-settings", "native"],
        vec![
            "new-request",
            "new-workspace",
            "open-folder",
            "open-workspaces",
            "import-open",
            "save",
            "close-tab",
        ],
        vec!["undo", "native", "native", "native", "native", "native"],
        vec![
            "palette",
            "toggle-sidebar",
            "toggle-inspector",
            "toggle-orientation",
            "toggle-console",
            "toggle-environments",
            "toggle-history",
            "toggle-assistant",
        ],
        vec![
            "send",
            "duplicate",
            "copy-curl",
            "request-code",
            "save-example",
            "compare-previous",
            "run-collection",
        ],
        vec![
            "native",
            "native",
            "detach-tab",
            "open-window",
            "api-design",
            "git-open",
            "extensions-open",
        ],
        vec!["cheatsheet"],
    ];
    assert_eq!(items, want);
}

#[test]
fn ac12_a_custom_item_ids_are_command_ids() {
    let app = TestApp::new("en");
    let m = app.menu();
    let ids: Vec<String> = commands(&m).iter().map(|e| shape(e)).collect();
    let unique: BTreeSet<&str> = ids.iter().map(String::as_str).collect();
    assert_eq!(unique.len(), ids.len(), "duplicate item id: {ids:?}");
    assert_eq!(unique, COMMAND_IDS.iter().copied().collect());
}

#[test]
fn ac12_a_labels_come_from_menu_ftl() {
    let app = TestApp::new("en");
    let values = menu_texts("en");
    for entry in app.menu().menus.iter().flat_map(|s| &s.items) {
        if let Some(l) = label(entry) {
            assert!(values.contains(l), "{l:?} is not in en/menu.ftl");
        }
    }
}

#[test]
fn ac12_c_accelerators_follow_menu_set_bindings() {
    let app = TestApp::new("en");
    app.set_bindings(json!([
        { "command": "duplicate", "accelerator": "CmdOrCtrl+D" },
        { "command": "toggle-environments", "accelerator": "Ctrl+E" },
        { "command": "palette", "accelerator": null },
    ]));
    let m = app.menu();
    assert_eq!(accelerator(&m, "duplicate").as_deref(), Some("CmdOrCtrl+D"));
    assert_eq!(
        accelerator(&m, "toggle-environments").as_deref(),
        Some("Ctrl+E")
    );
    assert_eq!(accelerator(&m, "palette"), None);
    assert_eq!(accelerator(&m, "send"), None);
}

#[test]
fn ac12_c_new_bindings_replace_the_previous_ones() {
    let app = TestApp::new("en");
    app.set_bindings(json!([{ "command": "duplicate", "accelerator": "CmdOrCtrl+D" }]));
    app.set_bindings(json!([{ "command": "send", "accelerator": "CmdOrCtrl+Enter" }]));
    let m = app.menu();
    assert_eq!(accelerator(&m, "duplicate"), None);
    assert_eq!(accelerator(&m, "send").as_deref(), Some("CmdOrCtrl+Enter"));
}

#[test]
fn ac12_d_language_change_relabels_and_keeps_accelerators() {
    let app = TestApp::new("en");
    app.set_bindings(json!([{ "command": "duplicate", "accelerator": "CmdOrCtrl+D" }]));
    app.set_language("vi");
    let m = app.menu();
    assert_eq!(m.menus[1].title, ftl_value("vi", "menu-file"));
    let values = menu_texts("vi");
    for entry in m.menus.iter().flat_map(|s| &s.items) {
        if let Some(l) = label(entry) {
            assert!(values.contains(l), "{l:?} is not in vi/menu.ftl");
        }
    }
    assert_eq!(accelerator(&m, "duplicate").as_deref(), Some("CmdOrCtrl+D"));
}

#[test]
fn ac12_d_every_menu_key_has_en_and_vi() {
    let keys = |lang: &str| -> BTreeSet<String> {
        ftl(lang)
            .into_iter()
            .filter(|(k, v)| {
                assert!(!v.is_empty(), "{lang}/menu.ftl: {k} is empty");
                k.starts_with("menu-")
            })
            .map(|(k, _)| k)
            .collect()
    };
    let en = keys("en");
    assert!(en.contains("menu-file"), "{en:?}");
    assert_eq!(en, keys("vi"));
}

/// Origin of the app's own pages: Tauri serves them from `http://tauri.localhost` on
/// Windows, and the capabilities grant commands only to that origin there.
#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";
