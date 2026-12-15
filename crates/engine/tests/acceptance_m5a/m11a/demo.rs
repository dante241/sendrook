//! The ROADMAP demo through the engine API in one flow on machine M with workspace W:
//! install and choose a theme, restart, force dark with Nord, then save a request as a
//! template, create a request from it and insert a snippet.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-31.a–b | `ac31_a_b_theme_and_template_demo_flow` |

use sendrook_model::{ParentRef, Theme};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac31_a_b_theme_and_template_demo_flow() {
    let w = workspace_w().await;
    let m = &w.m;

    // Themes: install Frost, choose it, restart, then Nord in Light mode.
    let frost = m
        .engine
        .theme_install(m.input("frost.sendrook-theme.json", F1), false)
        .await
        .unwrap();
    assert_eq!(frost.id, "file:frost");
    choose(&m.engine, Some("file:frost"));
    let restarted = m.restart();
    assert_eq!(restarted.active_theme().info.id, "file:frost");
    update(&restarted, |s| {
        s.theme = Theme::Light;
        s.color_theme = Some("builtin:nord".into());
    });
    assert_eq!(restarted.effective_mode(), Theme::Dark);

    // Templates: save List orders over Paginated GET, use it, insert Tenant headers.
    let e = w.engine();
    let saved = e
        .template_save_from_request(w.list_orders, "Paginated GET", true)
        .await
        .unwrap();
    assert_eq!(saved.info.path, PAGINATED_GET);
    let (id, tree) = e
        .create_request_from_template(ParentRef::Collection(w.shop), PAGINATED_GET, None, None)
        .await
        .unwrap();
    assert!(node(&tree.nodes, id).is_some(), "new request in the tree");
    let draft = e.insert_snippet(id, TENANT_HEADERS).await.unwrap();
    let headers = rows(&draft.request.headers);
    for want in [
        row("X-Tenant", "{{tenant}}", true),
        row("Accept", "application/json", true),
    ] {
        assert!(headers.contains(&want), "{want:?} not in {headers:?}");
    }
}
