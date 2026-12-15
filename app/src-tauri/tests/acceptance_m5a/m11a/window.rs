//! The Extensions window through IPC on `MockRuntime` with the real engine: one
//! `extensions` window on `index.html?view=extensions[&item=…]`, bound to the engine of
//! the window that opened it (or of the last main window when opened from Settings, idle
//! without one), rebound with `extensions://select` when another workspace opens it or
//! when the last main window of its engine closes, and the Window menu entry.
//! The binding is read through `template_list` from the Extensions window (W has a
//! template, W2 none, an idle engine has no workspace).
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-19.a–e | `ac19_*` |

use serde_json::{Value, json};

use super::support::*;
use crate::support::read;

fn extensions_count(fx: &Fx) -> usize {
    fx.labels().iter().filter(|l| *l == EXTENSIONS).count()
}

#[test]
fn ac19_a_opens_one_extensions_window_bound_to_the_caller() {
    let fx = fx();
    let ext = fx.open_extensions(fx.main(), Some("templates"));
    assert_eq!(extensions_count(&fx), 1, "{:?}", fx.labels());
    let url = ext.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(url.query(), Some("view=extensions&item=templates"), "{url}");
    let list = template_list(&ext);
    assert_eq!(list["workspace"], "Shop", "{list}");
    assert_eq!(
        template_paths(&list),
        vec![TENANT_HEADERS.to_owned()],
        "{list}"
    );
}

#[test]
fn ac19_b_opening_from_another_workspace_rebinds_and_selects() {
    let fx = fx2();
    let ext = fx.open_extensions(fx.main(), Some("templates"));
    let windows = fx.labels().len();
    let select = on_window(&ext, "extensions://select");
    let again = fx.open_extensions(fx.main2(), Some("theme:builtin:nord"));
    assert_eq!(again.label(), EXTENSIONS);
    assert_eq!(fx.labels().len(), windows, "no new window");
    assert_eq!(extensions_count(&fx), 1);
    select.wait("extensions://select for Nord in W2", |v| {
        *v == json!({ "item": "theme:builtin:nord", "workspace": "Shop" })
    });
    let list = template_list(&ext);
    assert_eq!(list["workspace"], "Shop", "{list}");
    assert!(template_paths(&list).is_empty(), "still bound to W: {list}");
}

/// Closes `main`: `window_close` returns once the window is released and its companions
/// are rebound. (A command of the label `main` afterwards would bind it to the idle
/// engine again, so the closed window is not probed.)
fn close_main(fx: &Fx) {
    ok(fx.main(), "window_close", json!({}));
}

#[test]
fn ac19_c_from_settings_without_a_main_window_binds_idle() {
    let fx = fx();
    let settings = fx.open_settings();
    close_main(&fx);
    let ext = fx.open_extensions(&settings, None);
    let list = template_list(&ext);
    assert_eq!(list["workspace"], Value::Null, "{list}");
    assert!(template_paths(&list).is_empty(), "{list}");
}

#[test]
fn ac19_c_from_settings_with_a_main_window_binds_its_engine() {
    let fx = fx();
    let settings = fx.open_settings();
    let ext = fx.open_extensions(&settings, Some("themes"));
    let list = template_list(&ext);
    assert_eq!(list["workspace"], "Shop", "{list}");
    assert_eq!(
        template_paths(&list),
        vec![TENANT_HEADERS.to_owned()],
        "{list}"
    );
}

#[test]
fn ac19_d_closing_the_last_main_window_rebinds_extensions_to_idle() {
    let fx = fx();
    let ext = fx.open_extensions(fx.main(), Some("templates"));
    let select = on_window(&ext, "extensions://select");
    close_main(&fx);
    select.wait("extensions://select to idle", |v| {
        *v == json!({ "item": null, "workspace": null })
    });
    let list = template_list(&ext);
    assert_eq!(list["workspace"], Value::Null, "{list}");
    assert!(template_paths(&list).is_empty(), "{list}");
    assert_eq!(extensions_count(&fx), 1, "the Extensions window stays open");
}

#[test]
fn ac19_e_window_menu_has_extensions_after_git() {
    let menu = read("src/menu.rs");
    let git = menu
        .find("Command(\"git-open\", \"menu-window-git\")")
        .expect("git-open entry");
    let rest = &menu[git..];
    let next = rest[1..]
        .find("Command(")
        .map(|i| &rest[i + 1..])
        .expect("an entry after git-open");
    assert!(
        next.starts_with("Command(\"extensions-open\", \"menu-window-extensions\")"),
        "next entry: {}",
        &next[..next.len().min(70)]
    );
    for lang in ["en", "vi"] {
        let ftl = read(&format!("../../locales/{lang}/menu.ftl"));
        assert!(
            ftl.lines()
                .any(|l| l.starts_with("menu-window-extensions =")),
            "{lang}/menu.ftl lacks menu-window-extensions"
        );
    }
}
