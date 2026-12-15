//! The theme store and registry of the engine on machine M: built-in themes, preview and
//! install of files into `<cfg>/themes/`, export and remove, the chosen theme across a
//! restart and when its file is gone, the effective light/dark mode, and themes
//! registered from outside (plugins).
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-05.a–d | `ac05_*` |
//! | AC-06.a–f | `ac06_*` |
//! | AC-07.a–d | `ac07_*` |
//! | AC-08.a–d | `ac08_*` |
//! | AC-09.a–b | `ac09_*` |
//! | AC-10.a–c | `ac10_*` |

use std::collections::BTreeMap;
use std::fs;

use sendrook_engine::Engine;
use sendrook_engine::themes::{normalized_json, parse_theme};
use sendrook_model::{
    THEME_SCHEMA, Theme, ThemeCatalog, ThemeDef, ThemeFonts, ThemeInfo, ThemeSource, ThemeSwatch,
    ThemeVariant, effective_mode,
};

use super::support::*;

const DEFAULT: &str = "builtin:sendrook-default";
const NORD: &str = "builtin:nord";
const FROST_FILE: &str = "frost.sendrook-theme.json";

async fn catalog(engine: &Engine) -> ThemeCatalog {
    engine
        .themes()
        .await
        .unwrap_or_else(|e| panic!("themes: {} {:?}", e.code(), e.args()))
}

fn ids(c: &ThemeCatalog) -> Vec<&str> {
    c.themes.iter().map(|t| t.id.as_str()).collect()
}

fn find<'a>(c: &'a ThemeCatalog, id: &str) -> &'a ThemeInfo {
    c.themes
        .iter()
        .find(|t| t.id == id)
        .unwrap_or_else(|| panic!("no {id} in {:?}", ids(c)))
}

/// Installs `bytes` written as `<tmp>/in/<name>`.
async fn install(m: &M, name: &str, bytes: &str, replace: bool) -> ThemeInfo {
    let path = m.input(name, bytes);
    m.engine
        .theme_install(path, replace)
        .await
        .unwrap_or_else(|e| panic!("install {name}: {} {:?}", e.code(), e.args()))
}

fn def_of(bytes: &str) -> ThemeDef {
    parse_theme(bytes.as_bytes()).unwrap().0
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_empty_store_lists_the_two_builtins() {
    let m = M::new();
    let c = catalog(&m.engine).await;
    assert_eq!(ids(&c), vec![DEFAULT, NORD]);
    let default = &c.themes[0];
    assert_eq!(default.source, ThemeSource::Builtin);
    assert!(default.light && default.dark, "{default:?}");
    assert_eq!(
        default.swatch,
        ThemeSwatch {
            side: Some("#e6e6ea".into()),
            main: Some("#ffffff".into()),
        }
    );
    let nord = &c.themes[1];
    assert_eq!(nord.source, ThemeSource::Builtin);
    assert!(!nord.light && nord.dark, "{nord:?}");
    assert_eq!(
        nord.swatch,
        ThemeSwatch {
            side: Some("#3b4252".into()),
            main: Some("#2e3440".into()),
        }
    );
    assert_eq!(c.active.info.id, DEFAULT);
    let colours = |v: &Option<ThemeVariant>| v.as_ref().map_or(0, |v| v.colors.len());
    assert_eq!(
        colours(&c.active.def.light) + colours(&c.active.def.dark),
        0
    );
    assert!(c.warnings.is_empty(), "{:?}", coded(&c.warnings));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_nord_dark_background_and_text() {
    let m = M::new();
    let out = m.out("nord.json");
    m.engine.theme_export(NORD, out.clone()).await.unwrap();
    let (def, _) = parse_theme(&fs::read(&out).unwrap()).unwrap();
    let dark = def.dark.expect("dark");
    assert_eq!(dark.colors["bg"], "#2e3440");
    assert_eq!(dark.colors["fg"], "#f2f4f8");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_builtins_cannot_be_removed() {
    let m = M::new();
    for id in [NORD, DEFAULT] {
        assert_eq!(
            fail(m.engine.theme_remove(id).await),
            (
                "color_theme.builtin_readonly".to_owned(),
                args(&[("id", id)])
            )
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_without_settings_folder_only_builtins_and_no_install() {
    let engine = storeless();
    assert_eq!(ids(&catalog(&engine).await), vec![DEFAULT, NORD]);
    let m = M::new();
    let f1 = m.input(FROST_FILE, F1);
    assert_eq!(
        fail(engine.theme_install(f1, false).await).0,
        "color_theme.no_store"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_preview_writes_nothing() {
    let m = M::new();
    let f1 = m.input(FROST_FILE, F1);
    let p = m.engine.theme_preview(f1).await.unwrap();
    assert_eq!(p.info.name, "Frost");
    assert!(p.warnings.is_empty(), "{:?}", coded(&p.warnings));
    assert_eq!(p.replaces, None);
    assert!(m.store_files().is_empty(), "{:?}", m.store_files());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_install_writes_the_normalized_file() {
    let m = M::new();
    let info = install(&m, FROST_FILE, F1, false).await;
    assert_eq!(info.id, "file:frost");
    assert_eq!(info.name, "Frost");
    assert_eq!(
        info.source,
        ThemeSource::File {
            file: FROST_FILE.into()
        }
    );
    assert_eq!(
        fs::read_to_string(m.stored(FROST_FILE)).unwrap(),
        normalized_json(&def_of(F1))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_second_install_gets_a_numbered_name() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let second = install(&m, FROST_FILE, F1, false).await;
    assert_eq!(second.name, "Frost (2)");
    assert_eq!(second.id, "file:frost-2");
    let text = fs::read_to_string(m.stored("frost-2.sendrook-theme.json")).unwrap();
    assert!(text.contains("\"name\": \"Frost (2)\""), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_preview_names_the_replaced_theme_and_replace_overwrites_it() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let p = m
        .engine
        .theme_preview(m.input(FROST_FILE, F1))
        .await
        .unwrap();
    assert_eq!(p.replaces.as_deref(), Some("file:frost"));
    let before = m.store_files();
    let info = install(&m, FROST_FILE, F1, true).await;
    assert_eq!(info.id, "file:frost");
    assert_eq!(m.store_files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_bad_file_leaves_the_store_and_builtin_names_are_never_taken() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let before = m.store_files();
    let f4 = m.input("bad.sendrook-theme.json", F4);
    assert_eq!(
        fail(m.engine.theme_install(f4, false).await).0,
        "color_theme.syntax"
    );
    assert_eq!(m.store_files(), before);

    let nord = install(&m, "nord.sendrook-theme.json", NORD_FILE, true).await;
    assert_eq!(nord.name, "Nord (2)");
    let c = catalog(&m.engine).await;
    let builtin = find(&c, NORD);
    assert_eq!(
        (builtin.name.as_str(), &builtin.source),
        ("Nord", &ThemeSource::Builtin)
    );
    let other = M::new();
    assert_eq!(
        install(&other, "nord.sendrook-theme.json", NORD_FILE, false)
            .await
            .name,
        "Nord (2)"
    );

    let p = m
        .engine
        .theme_preview(m.input("warn.sendrook-theme.json", F3))
        .await
        .unwrap();
    for (code, pairs) in [
        (
            "color_theme.invalid_color",
            vec![
                ("variant", "light"),
                ("key", "accent"),
                ("value", "var(--x)"),
            ],
        ),
        (
            "color_theme.unknown_key",
            vec![("variant", "light"), ("key", "row-tree")],
        ),
        (
            "color_theme.invalid_font",
            vec![("variant", "light"), ("key", "ui")],
        ),
        (
            "color_theme.low_contrast",
            vec![("variant", "light"), ("pair", "fg/bg"), ("ratio", "1.3")],
        ),
    ] {
        assert!(
            has(&p.warnings, code, &pairs),
            "{code}: {:?}",
            coded(&p.warnings)
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_f_install_with_warnings_stores_the_cleaned_theme() {
    let m = M::new();
    let info = install(&m, "warn.sendrook-theme.json", F3, false).await;
    assert_eq!(info.name, "Frost");
    let file = info.id.strip_prefix("file:").unwrap().to_owned() + ".sendrook-theme.json";
    let text = fs::read_to_string(m.stored(&file)).unwrap();
    assert_eq!(text, normalized_json(&def_of(F3)));
    assert!(!text.contains("row-tree"), "{text}");
    assert!(!text.contains("var(--x)"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_export_writes_the_stored_bytes() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let out = m.out("x.json");
    m.engine
        .theme_export("file:frost", out.clone())
        .await
        .unwrap();
    let bytes = fs::read(&out).unwrap();
    assert_eq!(bytes, fs::read(m.stored(FROST_FILE)).unwrap());
    assert_eq!(parse_theme(&bytes).unwrap().0, def_of(F1));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_builtin_nord_exports() {
    let m = M::new();
    let out = m.out("nord.json");
    m.engine.theme_export(NORD, out.clone()).await.unwrap();
    let (def, _) = parse_theme(&fs::read(&out).unwrap()).unwrap();
    assert_eq!(def.name, "Nord");
    assert!(def.light.is_none() && def.dark.is_some(), "{def:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_remove_moves_the_file_to_the_trash() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let removed = m.engine.theme_remove("file:frost").await.unwrap();
    assert!(
        removed.warnings.is_empty(),
        "{:?}",
        coded(&removed.warnings)
    );
    assert_eq!(removed.settings, None);
    assert_eq!(m.bin.paths(), vec![m.stored(FROST_FILE)]);
    assert!(!ids(&catalog(&m.engine).await).contains(&"file:frost"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_removing_the_chosen_theme_resets_the_setting() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let chosen = choose(&m.engine, Some("file:frost"));
    let removed = m.engine.theme_remove("file:frost").await.unwrap();
    assert_eq!(m.engine.user_settings().color_theme, None);
    let snap = removed.settings.expect("new settings snapshot");
    assert_eq!(snap.revision, chosen.revision + 1);
    assert_eq!(snap.settings.color_theme, None);
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);

    assert_eq!(
        fail(m.engine.theme_remove("file:zzz").await),
        (
            "color_theme.not_found".to_owned(),
            args(&[("id", "file:zzz")])
        )
    );
    assert_eq!(
        fail(m.engine.theme_export("file:zzz", m.out("z.json")).await).0,
        "color_theme.not_found"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_chosen_theme_is_active() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    choose(&m.engine, Some("file:frost"));
    let active = m.engine.active_theme();
    assert_eq!(active.info.id, "file:frost");
    assert_eq!(active.def.name, "Frost");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_chosen_theme_survives_a_restart() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    choose(&m.engine, Some("file:frost"));
    let again = m.restart();
    assert_eq!(again.active_theme().info.id, "file:frost");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_missing_file_falls_back_to_default_with_a_warning() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    choose(&m.engine, Some("file:frost"));
    fs::remove_file(m.stored(FROST_FILE)).unwrap();
    let again = m.restart();
    assert_eq!(again.active_theme().info.id, DEFAULT);
    let c = catalog(&again).await;
    assert_eq!(c.active.info.id, DEFAULT);
    assert!(
        has(&c.warnings, "color_theme.missing", &[("id", "file:frost")]),
        "{:?}",
        coded(&c.warnings)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_broken_store_file_is_skipped_and_unknown_builtin_is_missing() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    fs::write(m.stored("x.sendrook-theme.json"), "{ not json").unwrap();
    let c = catalog(&m.engine).await;
    assert!(
        has(
            &c.warnings,
            "color_theme.file_skipped",
            &[("file", "x.sendrook-theme.json")]
        ),
        "{:?}",
        coded(&c.warnings)
    );
    assert!(ids(&c).contains(&"file:frost"), "{:?}", ids(&c));

    choose(&m.engine, Some("builtin:zzz"));
    let again = m.restart();
    assert_eq!(again.active_theme().info.id, DEFAULT);
    let c = catalog(&again).await;
    assert_eq!(c.active.info.id, DEFAULT);
    assert!(
        has(&c.warnings, "color_theme.missing", &[("id", "builtin:zzz")]),
        "{:?}",
        coded(&c.warnings)
    );
}

fn variant() -> ThemeVariant {
    ThemeVariant {
        colors: BTreeMap::new(),
        fonts: ThemeFonts {
            ui: vec![],
            mono: vec![],
        },
    }
}

fn def(light: bool, dark: bool) -> ThemeDef {
    ThemeDef {
        schema: THEME_SCHEMA.into(),
        name: "T".into(),
        author: None,
        light: light.then(variant),
        dark: dark.then(variant),
    }
}

#[test]
fn ac09_a_effective_mode_follows_the_variants_of_the_theme() {
    let frost = def(true, true);
    let midnight = def(false, true);
    assert_eq!(effective_mode(Theme::System, &frost), Theme::System);
    assert_eq!(effective_mode(Theme::Light, &frost), Theme::Light);
    assert_eq!(effective_mode(Theme::Light, &midnight), Theme::Dark);
    assert_eq!(effective_mode(Theme::Dark, &def(true, false)), Theme::Light);
    assert_eq!(effective_mode(Theme::Light, &def(false, true)), Theme::Dark);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_single_variant_themes_force_the_mode() {
    let m = M::new();
    assert_eq!(m.engine.active_theme().forced, None, "Default");
    install(&m, FROST_FILE, F1, false).await;
    install(&m, "midnight.sendrook-theme.json", F2, false).await;
    for (id, forced) in [
        ("file:frost", None),
        ("file:midnight", Some(Theme::Dark)),
        (NORD, Some(Theme::Dark)),
        (DEFAULT, None),
    ] {
        choose(&m.engine, Some(id));
        let active = m.engine.active_theme();
        assert_eq!(active.info.id, id);
        assert_eq!(active.forced, forced, "{id}");
    }
    update(&m.engine, |s| {
        s.theme = Theme::Light;
        s.color_theme = Some(NORD.into());
    });
    assert_eq!(m.engine.effective_mode(), Theme::Dark);
    choose(&m.engine, None);
    assert_eq!(m.engine.effective_mode(), Theme::Light);
}

const AURORA: &str = "plugin:p1:aurora";

fn p1() -> ThemeSource {
    ThemeSource::Plugin {
        plugin_id: "p1".into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_external_theme_is_listed_after_file_themes() {
    let m = M::new();
    install(&m, FROST_FILE, F1, false).await;
    let warnings = m
        .engine
        .register_external_theme(AURORA, p1(), f2_named("Aurora").as_bytes())
        .await
        .unwrap();
    assert!(warnings.is_empty(), "{:?}", coded(&warnings));
    let c = catalog(&m.engine).await;
    assert_eq!(ids(&c), vec![DEFAULT, NORD, "file:frost", AURORA]);
    let aurora = find(&c, AURORA);
    assert_eq!(aurora.name, "Aurora");
    assert_eq!(aurora.source, p1());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_unregistering_the_chosen_external_theme_falls_back() {
    let m = M::new();
    m.engine
        .register_external_theme(AURORA, p1(), f2_named("Aurora").as_bytes())
        .await
        .unwrap();
    choose(&m.engine, Some(AURORA));
    assert_eq!(m.engine.active_theme().info.id, AURORA);
    assert_eq!(m.engine.active_theme().def.name, "Aurora");
    assert!(m.engine.unregister_external_theme(AURORA));
    let c = catalog(&m.engine).await;
    assert!(!ids(&c).contains(&AURORA), "{:?}", ids(&c));
    assert_eq!(c.active.info.id, DEFAULT);
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);
    assert!(
        has(&c.warnings, "color_theme.missing", &[("id", AURORA)]),
        "{:?}",
        coded(&c.warnings)
    );
    assert!(!m.engine.unregister_external_theme(AURORA));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_bad_bytes_or_id_are_refused() {
    let m = M::new();
    assert_eq!(
        fail(
            m.engine
                .register_external_theme(AURORA, p1(), F4.as_bytes())
                .await
        )
        .0,
        "color_theme.syntax"
    );
    assert!(!ids(&catalog(&m.engine).await).contains(&AURORA));
    assert_eq!(
        fail(
            m.engine
                .register_external_theme("x:aurora", p1(), f2_named("Aurora").as_bytes())
                .await
        ),
        (
            "color_theme.not_found".to_owned(),
            args(&[("id", "x:aurora")])
        )
    );
}
