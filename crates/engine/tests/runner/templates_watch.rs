//! The workspace watcher over `templates/` of workspace W: a template file changed
//! outside the app gives one `TemplatesChanged` and never a workspace reload; the
//! engine's own template writes are reported once, not again by the watcher;
//! `specs/` and `collections/` keep their own events.

use std::fs;
use std::time::Duration;

use sendrook_engine::EngineError;
use sendrook_model::{KeyValue, SnippetDef, TemplatesChanged, WorkspaceEvent, to_yaml};
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, timeout};

use crate::templates_support::{W, workspace_w};

/// A change written outside the app is reported within this long.
const BUDGET: Duration = Duration::from_secs(2);
/// Window in which no further event may come.
const QUIET: Duration = Duration::from_millis(2500);
/// Upper bound for an event that must come.
const WAIT: Duration = Duration::from_secs(5);

/// Every event received during `window`.
async fn collect<T: Clone>(rx: &mut Receiver<T>, window: Duration) -> Vec<T> {
    let deadline = Instant::now() + window;
    let mut out = vec![];
    while let Ok(Ok(v)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        out.push(v);
    }
    out
}

/// The first event matching `pred` within `budget`.
async fn first<T: Clone>(
    rx: &mut Receiver<T>,
    budget: Duration,
    mut pred: impl FnMut(&T) -> bool,
) -> Option<T> {
    let deadline = Instant::now() + budget;
    while let Ok(Ok(v)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        if pred(&v) {
            return Some(v);
        }
    }
    None
}

fn code(e: EngineError) -> String {
    e.code().to_owned()
}

/// Asserts that during [`QUIET`] exactly one `TemplatesChanged` comes and no
/// workspace event; returns it.
async fn only_one(
    templates: &mut Receiver<TemplatesChanged>,
    events: &mut Receiver<WorkspaceEvent>,
) -> TemplatesChanged {
    let got = collect(templates, QUIET).await;
    assert_eq!(got.len(), 1, "{got:?}");
    let reloads = collect(events, Duration::ZERO).await;
    assert!(reloads.is_empty(), "workspace events: {reloads:#?}");
    got.into_iter().next().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_template_written_outside_the_app_reports_once_without_reload() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut events = w.engine().subscribe();
    let snippet = SnippetDef {
        name: "New".into(),
        description: None,
        headers: vec![KeyValue::new("X-New", "1")],
        body: None,
    };
    let outside = w.m.input("new.snippet.yaml", to_yaml(&snippet).unwrap());
    let written = Instant::now();
    fs::rename(&outside, w.root.join("templates/new.snippet.yaml")).unwrap();

    let got = first(&mut templates, BUDGET, |_| true)
        .await
        .expect("a TemplatesChanged within 2 s");
    assert!(written.elapsed() <= BUDGET);
    assert_eq!(
        got,
        TemplatesChanged {
            paths: vec!["templates/new.snippet.yaml".into()],
        }
    );
    let more = collect(&mut templates, QUIET).await;
    assert!(more.is_empty(), "second TemplatesChanged: {more:?}");
    let reloads = collect(&mut events, Duration::ZERO).await;
    assert!(reloads.is_empty(), "workspace events: {reloads:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_snippet_save_reports_its_path_once() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut events = w.engine().subscribe();
    let def = SnippetDef {
        name: "Trace".into(),
        description: None,
        headers: vec![KeyValue::new("X-Trace", "{{trace}}")],
        body: None,
    };
    let saved = w.engine().snippet_save("Trace", def, false).await.unwrap();

    let got = only_one(&mut templates, &mut events).await;
    assert!(got.paths.contains(&saved.info.path), "{got:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_rename_reports_old_and_new_path_once_and_refuses_an_existing_name() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut events = w.engine().subscribe();
    let info = w
        .engine()
        .template_rename(W::TENANT_HEADERS, "Paged")
        .await
        .unwrap();
    assert_eq!(info.path, "templates/paged.snippet.yaml");
    assert!(w.root.join(&info.path).is_file());
    assert!(!w.root.join(W::TENANT_HEADERS).exists());

    let got = only_one(&mut templates, &mut events).await;
    for p in [W::TENANT_HEADERS, info.path.as_str()] {
        assert!(got.paths.iter().any(|x| x == p), "{p} not in {got:?}");
    }

    let e = w
        .engine()
        .template_rename(&info.path, "JSON body")
        .await
        .unwrap_err();
    assert_eq!(code(e), "request_template.exists");
    assert!(w.root.join(&info.path).is_file());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_delete_trashes_the_file_reports_once_and_refuses_an_unknown_path() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut events = w.engine().subscribe();
    w.engine().template_delete(W::JSON_BODY).await.unwrap();
    {
        let trashed = w.m.bin.got.lock().unwrap();
        assert_eq!(trashed.len(), 1, "{trashed:?}");
        assert!(trashed[0].ends_with(W::JSON_BODY), "{trashed:?}");
    }
    assert!(!w.root.join(W::JSON_BODY).exists());

    let got = only_one(&mut templates, &mut events).await;
    assert!(got.paths.iter().any(|p| p == W::JSON_BODY), "{got:?}");

    let e = w
        .engine()
        .template_delete("templates/none.snippet.yaml")
        .await
        .unwrap_err();
    assert_eq!(code(e), "request_template.not_found");
}

const SPEC: &str = "openapi: 3.1.0\ninfo:\n  title: A\n  version: 1.0.0\npaths: {}\n";

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_specs_and_collections_keep_their_events() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let mut specs = w.engine().subscribe_specs();
    let mut events = w.engine().subscribe();

    fs::create_dir_all(w.root.join("specs")).unwrap();
    fs::write(w.root.join("specs/a.yaml"), SPEC).unwrap();
    first(&mut specs, WAIT, |c| c.path == "specs/a.yaml")
        .await
        .expect("SpecChanged for specs/a.yaml");

    let file = w.root.join("collections/shop/list-orders.req.yaml");
    let text = fs::read_to_string(&file).unwrap();
    let edited = text.replace("{{baseUrl}}/orders", "{{baseUrl}}/orders-2");
    assert_ne!(edited, text);
    fs::write(&file, edited).unwrap();
    first(&mut events, WAIT, |e| e.changed.contains(&w.list_orders))
        .await
        .expect("WorkspaceEvent reloading List orders");

    let got = collect(&mut templates, QUIET).await;
    assert!(got.is_empty(), "TemplatesChanged: {got:?}");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_template_symlink_leaving_the_workspace_is_never_read() {
    let w = workspace_w().await;
    let mut templates = w.engine().subscribe_templates();
    let snippet = SnippetDef {
        name: "Outside".into(),
        description: None,
        headers: vec![KeyValue::new("X-Outside", "1")],
        body: None,
    };
    let outside =
        w.m.input("outside.snippet.yaml", to_yaml(&snippet).unwrap());
    assert!(!outside.starts_with(&w.root));
    std::os::unix::fs::symlink(&outside, w.root.join("templates/outside.snippet.yaml")).unwrap();
    fs::write(
        &outside,
        to_yaml(&SnippetDef {
            name: "Changed".into(),
            ..snippet.clone()
        })
        .unwrap(),
    )
    .unwrap();
    let got = collect(&mut templates, QUIET).await;
    assert!(got.is_empty(), "TemplatesChanged: {got:?}");

    // The watcher still reports a template file inside the workspace.
    fs::write(
        w.root.join("templates/inside.snippet.yaml"),
        to_yaml(&snippet).unwrap(),
    )
    .unwrap();
    let got = first(&mut templates, WAIT, |_| true)
        .await
        .expect("TemplatesChanged for templates/inside.snippet.yaml");
    assert_eq!(got.paths, vec!["templates/inside.snippet.yaml".to_owned()]);
}
