// Theme store of machine M through the engine: built-in themes, install with preview,
// export, remove through the trash bin, the theme in use from the `color_theme`
// setting (also after a restart), forced modes and themes registered from outside.

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use sendrook_engine::themes::{normalized_json, parse_theme};
use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{Diagnostic, SettingsSnapshot, Theme, ThemeSource, ThemeSwatch};
use sendrook_storage::{MemoryStore, SecretStore};

use crate::templates_support::{F1, F2, F3, F4, M};

const DEFAULT: &str = "builtin:sendrook-default";
const NORD: &str = "builtin:nord";
const AURORA: &str = "plugin:p1:aurora";

/// Code and args of an engine error.
fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Whether `ws` has a warning `code` whose args include every pair.
fn has(ws: &[Diagnostic], code: &str, pairs: &[(&str, &str)]) -> bool {
    ws.iter().any(|w| {
        w.code == code
            && pairs
                .iter()
                .all(|(k, v)| w.args.get(*k).map(String::as_str) == Some(*v))
    })
}

/// File names in the theme store, sorted (none when the folder does not exist).
fn store_files(m: &M) -> Vec<String> {
    let mut names: Vec<String> = match fs::read_dir(m.themes()) {
        Ok(dir) => dir
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names
}

/// Sets the `color_theme` setting.
fn select(engine: &Engine, id: Option<&str>) -> SettingsSnapshot {
    let snap = engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.color_theme = id.map(str::to_owned);
    engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap()
}

async fn ids(engine: &Engine) -> Vec<String> {
    let catalog = engine.themes().await.unwrap();
    catalog.themes.into_iter().map(|t| t.id).collect()
}

/// M with Frost (F1) installed.
async fn with_frost() -> M {
    let m = M::new();
    let f1 = m.input("frost.json", F1);
    m.engine.theme_install(f1, false).await.unwrap();
    m
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_empty_store_lists_the_two_builtins() {
    let m = M::new();
    let catalog = m.engine.themes().await.unwrap();
    let got: Vec<&str> = catalog.themes.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(got, [DEFAULT, NORD]);

    let default = &catalog.themes[0];
    assert_eq!(default.source, ThemeSource::Builtin);
    assert!(default.light && default.dark);
    assert_eq!(
        default.swatch,
        ThemeSwatch {
            side: Some("#e6e6ea".to_owned()),
            main: Some("#ffffff".to_owned()),
        }
    );
    let nord = &catalog.themes[1];
    assert_eq!(nord.source, ThemeSource::Builtin);
    assert!(!nord.light && nord.dark);
    assert_eq!(
        nord.swatch,
        ThemeSwatch {
            side: Some("#3b4252".to_owned()),
            main: Some("#2e3440".to_owned()),
        }
    );

    assert_eq!(catalog.active.info.id, DEFAULT);
    let def = &catalog.active.def;
    assert!(def.light.as_ref().unwrap().colors.is_empty());
    assert!(def.dark.as_ref().unwrap().colors.is_empty());
    assert_eq!(catalog.warnings, []);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_nord_dark_colors() {
    let m = M::new();
    select(&m.engine, Some(NORD));
    let active = m.engine.active_theme();
    assert_eq!(active.info.id, NORD);
    let dark = active.def.dark.unwrap();
    assert_eq!(dark.colors["bg"], "#2e3440");
    assert_eq!(dark.colors["fg"], "#f2f4f8");
    assert!(active.def.light.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_builtins_cannot_be_removed() {
    let m = M::new();
    for id in [NORD, DEFAULT] {
        let e = m.engine.theme_remove(id).await.unwrap_err();
        assert_eq!(
            err(e),
            (
                "color_theme.builtin_readonly".to_owned(),
                args(&[("id", id)])
            )
        );
    }
    assert_eq!(ids(&m.engine).await, [DEFAULT, NORD]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_no_settings_path_has_no_store() {
    let m = M::new();
    let options = SharedOptions {
        settings_path: None,
        secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
        ..SharedOptions::default()
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    assert_eq!(ids(&engine).await, [DEFAULT, NORD]);
    let e = engine
        .theme_install(m.input("frost.json", F1), false)
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "color_theme.no_store");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_preview_writes_nothing() {
    let m = M::new();
    let preview = m
        .engine
        .theme_preview(m.input("frost.json", F1))
        .await
        .unwrap();
    assert_eq!(preview.info.name, "Frost");
    assert_eq!(preview.info.id, "file:frost");
    assert_eq!(preview.warnings, []);
    assert_eq!(preview.replaces, None);
    assert_eq!(store_files(&m), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_install_writes_normalized_json() {
    let m = M::new();
    let info = m
        .engine
        .theme_install(m.input("frost.json", F1), false)
        .await
        .unwrap();
    assert_eq!(info.id, "file:frost");
    assert_eq!(info.name, "Frost");
    assert_eq!(
        info.source,
        ThemeSource::File {
            file: "frost.sendrook-theme.json".to_owned()
        }
    );
    let bytes = fs::read_to_string(m.themes().join("frost.sendrook-theme.json")).unwrap();
    let (def, _) = parse_theme(F1.as_bytes()).unwrap();
    assert_eq!(bytes, normalized_json(&def));
    assert!(ids(&m.engine).await.contains(&"file:frost".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_same_name_gets_a_number() {
    let m = with_frost().await;
    let info = m
        .engine
        .theme_install(m.input("frost.json", F1), false)
        .await
        .unwrap();
    assert_eq!(info.name, "Frost (2)");
    assert_eq!(info.id, "file:frost-2");
    assert_eq!(
        info.source,
        ThemeSource::File {
            file: "frost-2.sendrook-theme.json".to_owned()
        }
    );
    let text = fs::read_to_string(m.themes().join("frost-2.sendrook-theme.json")).unwrap();
    assert!(text.contains(r#""name": "Frost (2)""#), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_replace_overwrites_the_same_name() {
    let m = with_frost().await;
    let f1 = m.input("frost.json", F1);
    let preview = m.engine.theme_preview(f1.clone()).await.unwrap();
    assert_eq!(preview.replaces.as_deref(), Some("file:frost"));
    let before = store_files(&m);
    let info = m.engine.theme_install(f1, true).await.unwrap();
    assert_eq!(info.id, "file:frost");
    assert_eq!(store_files(&m), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_bad_file_and_builtin_name_and_preview_warnings() {
    let m = with_frost().await;
    let before = store_files(&m);
    let e = m
        .engine
        .theme_install(m.input("bad.json", F4), false)
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "color_theme.syntax");
    assert_eq!(store_files(&m), before);

    let nord = r##"{"schema":"sendrook.theme/1","name":"Nord","dark":{"colors":{"bg":"#000000","fg":"#ffffff"}}}"##;
    for replace in [true, false] {
        let fresh = M::new();
        let path = fresh.input("nord.json", nord);
        let info = fresh.engine.theme_install(path, replace).await.unwrap();
        assert_eq!(info.name, "Nord (2)", "replace {replace}");
        assert_ne!(info.id, NORD);
        assert!(matches!(info.source, ThemeSource::File { .. }));
        let catalog = fresh.engine.themes().await.unwrap();
        let builtin = catalog.themes.iter().find(|t| t.id == NORD).unwrap();
        assert_eq!(builtin.name, "Nord");
        assert_eq!(builtin.source, ThemeSource::Builtin);
    }

    let preview = m
        .engine
        .theme_preview(m.input("f3.json", F3))
        .await
        .unwrap();
    let w = &preview.warnings;
    for key in ["accent", "bg-2", "bg-3", "sep"] {
        let ok = has(
            w,
            "color_theme.invalid_color",
            &[("variant", "light"), ("key", key)],
        );
        assert!(ok, "{key}: {w:?}");
    }
    assert!(
        has(w, "color_theme.unknown_key", &[("key", "row-tree")]),
        "{w:?}"
    );
    for key in ["ui", "mono"] {
        assert!(
            has(w, "color_theme.invalid_font", &[("key", key)]),
            "{key}: {w:?}"
        );
    }
    let low = [("variant", "light"), ("pair", "fg/bg"), ("ratio", "1.3")];
    assert!(has(w, "color_theme.low_contrast", &low), "{w:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_install_drops_invalid_entries() {
    let m = M::new();
    let info = m
        .engine
        .theme_install(m.input("f3.json", F3), false)
        .await
        .unwrap();
    assert_eq!(info.name, "Frost");
    let ThemeSource::File { file } = info.source else {
        panic!("{:?}", info.source)
    };
    let text = fs::read_to_string(m.themes().join(file)).unwrap();
    let (def, _) = parse_theme(F3.as_bytes()).unwrap();
    assert_eq!(text, normalized_json(&def));
    assert!(!text.contains("row-tree"), "{text}");
    assert!(!text.contains("var(--x)"), "{text}");
    let (stored, _) = parse_theme(text.as_bytes()).unwrap();
    assert!(!stored.light.unwrap().colors.contains_key("accent"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_export_file_theme_is_the_store_bytes() {
    let m = with_frost().await;
    let out = m.base.join("in/x.json");
    m.engine
        .theme_export("file:frost", out.clone())
        .await
        .unwrap();
    let stored = fs::read(m.themes().join("frost.sendrook-theme.json")).unwrap();
    let exported = fs::read(&out).unwrap();
    assert_eq!(exported, stored);
    assert_eq!(
        parse_theme(&exported).unwrap().0,
        parse_theme(&stored).unwrap().0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_export_nord() {
    let m = M::new();
    let out = m.base.join("in/nord.json");
    m.engine.theme_export(NORD, out.clone()).await.unwrap();
    let (def, _) = parse_theme(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(def.name, "Nord");
    assert!(def.light.is_none());
    assert!(def.dark.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_remove_moves_the_file_to_the_trash() {
    let m = with_frost().await;
    let removed = m.engine.theme_remove("file:frost").await.unwrap();
    assert_eq!(removed.warnings, []);
    assert_eq!(removed.settings, None);
    assert_eq!(
        *m.bin.got.lock().unwrap(),
        [m.themes().join("frost.sendrook-theme.json")]
    );
    assert!(!ids(&m.engine).await.contains(&"file:frost".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_remove_theme_in_use_and_unknown_ids() {
    let m = with_frost().await;
    let selected = select(&m.engine, Some("file:frost"));
    let removed = m.engine.theme_remove("file:frost").await.unwrap();
    assert_eq!(m.engine.user_settings().color_theme, None);
    assert_eq!(removed.settings.unwrap().revision, selected.revision + 1);
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);

    let not_found = (
        "color_theme.not_found".to_owned(),
        args(&[("id", "file:zzz")]),
    );
    let e = m.engine.theme_remove("file:zzz").await.unwrap_err();
    assert_eq!(err(e), not_found);
    let out = m.base.join("in/zzz.json");
    let e = m.engine.theme_export("file:zzz", out).await.unwrap_err();
    assert_eq!(err(e).0, "color_theme.not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_selecting_a_file_theme() {
    let m = with_frost().await;
    select(&m.engine, Some("file:frost"));
    let active = m.engine.active_theme();
    assert_eq!(active.info.id, "file:frost");
    assert_eq!(active.def.name, "Frost");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_selection_survives_a_restart() {
    let m = with_frost().await;
    select(&m.engine, Some("file:frost"));
    let engine = m.restart();
    assert_eq!(engine.active_theme().info.id, "file:frost");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_missing_file_falls_back_to_default() {
    let m = with_frost().await;
    select(&m.engine, Some("file:frost"));
    fs::remove_file(m.themes().join("frost.sendrook-theme.json")).unwrap();
    let engine = m.restart();
    assert_eq!(engine.active_theme().info.id, DEFAULT);
    let catalog = engine.themes().await.unwrap();
    assert_eq!(catalog.active.info.id, DEFAULT);
    let w = &catalog.warnings;
    assert!(
        has(w, "color_theme.missing", &[("id", "file:frost")]),
        "{w:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_broken_store_file_and_unknown_builtin() {
    let m = with_frost().await;
    fs::write(m.themes().join("x.sendrook-theme.json"), "{not json").unwrap();
    let catalog = m.engine.themes().await.unwrap();
    let w = &catalog.warnings;
    let skipped = [("file", "x.sendrook-theme.json")];
    assert!(has(w, "color_theme.file_skipped", &skipped), "{w:?}");
    assert!(catalog.themes.iter().any(|t| t.id == "file:frost"));

    select(&m.engine, Some("builtin:zzz"));
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);
    let engine = m.restart();
    assert_eq!(engine.active_theme().info.id, DEFAULT);
    let catalog = engine.themes().await.unwrap();
    assert_eq!(catalog.active.info.id, DEFAULT);
    let w = &catalog.warnings;
    assert!(
        has(w, "color_theme.missing", &[("id", "builtin:zzz")]),
        "{w:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_forced_mode_and_effective_mode() {
    let m = with_frost().await;
    let midnight = m
        .engine
        .theme_install(m.input("midnight.json", F2), false)
        .await
        .unwrap();
    let cases = [
        (NORD, Some(Theme::Dark)),
        (midnight.id.as_str(), Some(Theme::Dark)),
        ("file:frost", None),
        (DEFAULT, None),
    ];
    for (id, forced) in cases {
        select(&m.engine, Some(id));
        let active = m.engine.active_theme();
        assert_eq!(active.info.id, id);
        assert_eq!(active.forced, forced, "{id}");
    }

    let snap = m.engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.theme = Theme::Light;
    settings.color_theme = Some(NORD.to_owned());
    m.engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    assert_eq!(m.engine.effective_mode(), Theme::Dark);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_registered_theme_follows_file_themes() {
    let m = with_frost().await;
    let aurora = F2.replace("Midnight", "Aurora");
    let source = ThemeSource::Plugin {
        plugin_id: "p1".to_owned(),
    };
    m.engine
        .register_external_theme(AURORA, source.clone(), aurora.as_bytes())
        .await
        .unwrap();
    let catalog = m.engine.themes().await.unwrap();
    let at = catalog.themes.iter().position(|t| t.id == AURORA).unwrap();
    assert_eq!(catalog.themes[at].name, "Aurora");
    assert_eq!(catalog.themes[at].source, source);
    let last_file = catalog
        .themes
        .iter()
        .rposition(|t| matches!(t.source, ThemeSource::File { .. }))
        .unwrap();
    assert!(at > last_file, "{:?}", catalog.themes);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_select_then_unregister() {
    let m = M::new();
    let aurora = F2.replace("Midnight", "Aurora");
    let source = ThemeSource::Plugin {
        plugin_id: "p1".to_owned(),
    };
    m.engine
        .register_external_theme(AURORA, source, aurora.as_bytes())
        .await
        .unwrap();
    select(&m.engine, Some(AURORA));
    let active = m.engine.active_theme();
    assert_eq!(active.info.id, AURORA);
    assert_eq!(active.def.name, "Aurora");

    assert!(m.engine.unregister_external_theme(AURORA));
    assert!(!ids(&m.engine).await.contains(&AURORA.to_owned()));
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);
    let catalog = m.engine.themes().await.unwrap();
    assert_eq!(catalog.active.info.id, DEFAULT);
    let w = &catalog.warnings;
    assert!(has(w, "color_theme.missing", &[("id", AURORA)]), "{w:?}");
    assert!(!m.engine.unregister_external_theme(AURORA));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_bad_bytes_and_foreign_ids_are_refused() {
    let m = M::new();
    let source = ThemeSource::Plugin {
        plugin_id: "p1".to_owned(),
    };
    let e = m
        .engine
        .register_external_theme(AURORA, source.clone(), F4.as_bytes())
        .await
        .unwrap_err();
    assert_eq!(err(e).0, "color_theme.syntax");
    assert!(!ids(&m.engine).await.contains(&AURORA.to_owned()));

    let aurora = F2.replace("Midnight", "Aurora");
    let e = m
        .engine
        .register_external_theme("x:aurora", source, aurora.as_bytes())
        .await
        .unwrap_err();
    assert_eq!(
        err(e),
        (
            "color_theme.not_found".to_owned(),
            args(&[("id", "x:aurora")])
        )
    );
    assert!(!ids(&m.engine).await.contains(&"x:aurora".to_owned()));
}
