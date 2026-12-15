//! `templates/` under the workspace watcher of W: one `TemplatesChanged` per change made
//! outside the app or through the engine (the engine's own write is not reported twice),
//! never a workspace reload for it, while `specs/` and `collections/` keep their events.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-17.a–e | `ac17_*` |

use std::fs;

use sendrook_model::{SnippetDef, TemplatesChanged, to_yaml};

use super::support::*;

/// Asserts nothing more comes on `rx` during [`QUIET`].
async fn quiet<T: Clone + std::fmt::Debug>(
    rx: &mut tokio::sync::broadcast::Receiver<T>,
    what: &str,
) {
    let extra = recv_where(rx, QUIET, |_| true).await;
    assert!(extra.is_none(), "unexpected {what}: {extra:?}");
}

/// The next `TemplatesChanged` within [`WAIT`].
async fn changed(rx: &mut tokio::sync::broadcast::Receiver<TemplatesChanged>) -> TemplatesChanged {
    recv_where(rx, WAIT, |_| true)
        .await
        .expect("a TemplatesChanged")
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_file_written_outside_the_app_reports_once_without_reload() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut events = w.engine().subscribe();
    settle(&mut templates).await;
    settle(&mut events).await;
    let snippet = SnippetDef {
        name: "New".into(),
        description: None,
        headers: vec![sendrook_model::KeyValue::new("X-New", "1")],
        body: None,
    };
    fs::write(
        w.file("templates/new.snippet.yaml"),
        to_yaml(&snippet).unwrap(),
    )
    .unwrap();
    let got = recv_where(&mut templates, BUDGET, |_| true)
        .await
        .expect("TemplatesChanged within 2 s");
    assert_eq!(
        got,
        TemplatesChanged {
            paths: vec!["templates/new.snippet.yaml".into()],
        }
    );
    quiet(&mut templates, "second TemplatesChanged").await;
    let reloads = drain(&mut events);
    assert!(reloads.is_empty(), "workspace events: {reloads:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_snippet_save_reports_once() {
    let w = workspace_w().await;
    let mut rx = w.engine().subscribe_templates();
    settle(&mut rx).await;
    let saved = w
        .engine()
        .snippet_save(
            "Trace",
            SnippetDef {
                name: "Trace".into(),
                description: None,
                headers: vec![sendrook_model::KeyValue::new("X-Trace", "{{trace}}")],
                body: None,
            },
            false,
        )
        .await
        .unwrap();
    let got = changed(&mut rx).await;
    assert!(got.paths.contains(&saved.info.path), "{got:?}");
    quiet(&mut rx, "second TemplatesChanged").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_rename_reports_old_and_new_path_once() {
    let w = workspace_w().await;
    let mut rx = w.engine().subscribe_templates();
    settle(&mut rx).await;
    let info = w
        .engine()
        .template_rename(TENANT_HEADERS, "Paged")
        .await
        .unwrap();
    assert_eq!(info.path, "templates/paged.snippet.yaml");
    let got = changed(&mut rx).await;
    for p in [TENANT_HEADERS, info.path.as_str()] {
        assert!(got.paths.iter().any(|x| x == p), "{p} not in {got:?}");
    }
    quiet(&mut rx, "second TemplatesChanged").await;
    assert_eq!(
        fail(w.engine().template_rename(&info.path, "JSON body").await).0,
        "request_template.exists"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_delete_trashes_and_reports_once() {
    let w = workspace_w().await;
    let mut rx = w.engine().subscribe_templates();
    settle(&mut rx).await;
    w.engine().template_delete(JSON_BODY).await.unwrap();
    assert_eq!(w.m.bin.paths(), vec![w.file(JSON_BODY)]);
    let got = changed(&mut rx).await;
    assert!(got.paths.iter().any(|p| p == JSON_BODY), "{got:?}");
    quiet(&mut rx, "second TemplatesChanged").await;
    assert_eq!(
        fail(
            w.engine()
                .template_delete("templates/none.snippet.yaml")
                .await
        )
        .0,
        "request_template.not_found"
    );
}

const SPEC: &str = "openapi: 3.1.0\ninfo:\n  title: A\n  version: 1.0.0\npaths: {}\n";

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_specs_and_collections_keep_their_events() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut specs = w.engine().subscribe_specs();
    let mut events = w.engine().subscribe();
    settle(&mut templates).await;
    settle(&mut specs).await;
    settle(&mut events).await;

    fs::create_dir_all(w.file("specs")).unwrap();
    fs::write(w.file("specs/a.yaml"), SPEC).unwrap();
    recv_where(&mut specs, WAIT, |c| c.path == "specs/a.yaml")
        .await
        .expect("SpecChanged for specs/a.yaml");

    let text = w.text(LIST_ORDERS_FILE);
    let edited = text.replace("{{baseUrl}}/orders", "{{baseUrl}}/orders-2");
    assert_ne!(edited, text);
    fs::write(w.file(LIST_ORDERS_FILE), edited).unwrap();
    recv_where(&mut events, WAIT, |e| e.changed.contains(&w.list_orders))
        .await
        .expect("WorkspaceEvent reloading List orders");

    quiet(&mut templates, "TemplatesChanged").await;
}
