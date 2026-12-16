//! Settings layers (default < user < workspace < collection < folder < request)
//! with the source of every effective value, and the user settings file.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Extra, Folder, Id, Item, Request, RequestEdit,
    RequestSettings, SettingsLevel, SettingsTarget, Theme, UserSettings, Workspace,
};
use sendrook_workspace::FileIndex;

/// Answers each connection after `delay`.
fn slow_server(delay: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let _ = stream.read(&mut buf);
                thread::sleep(delay);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok",
                );
            });
        }
    });
    base
}

fn settings(timeout_ms: Option<u64>, verify_tls: Option<bool>) -> RequestSettings {
    RequestSettings {
        timeout_ms,
        verify_tls,
        ..RequestSettings::default()
    }
}

/// Workspace (timeout `ws_timeout`) → collection → folder (`verify_tls: false`)
/// → request with no settings of its own, saved at `dir`. Returns (folder, request).
fn layered_workspace(dir: &Path, ws_timeout: Option<u64>, url: &str) -> (Id, Id) {
    let request = Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "slow".into(),
        method: "GET".into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    };
    let folder = Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "insecure".into(),
        auth: Auth::Inherit,
        settings: settings(None, Some(false)),
        items: vec![Item::Request(request.clone())],
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "layers".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: settings(ws_timeout, None),
        collections: vec![Collection {
            variables: vec![],
            headers: vec![],
            id: Id::new(),
            name: "api".into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            items: vec![Item::Folder(folder.clone())],
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }],
        examples: Default::default(),
        extra: Extra::new(),
    };
    sendrook_workspace::save(&ws, dir, &mut FileIndex::default()).unwrap();
    (folder.id, request.id)
}

/// Engine whose user layer sets `timeout_ms: 30000`.
fn engine_with_user_timeout() -> Engine {
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine
        .set_user_settings_checked(
            UserSettings {
                defaults: settings(Some(30_000), None),
                ..UserSettings::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    engine
}

// ---------- explain ----------

#[tokio::test]
async fn ac_08_a_explain_reports_value_and_source_of_each_field() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, req) = layered_workspace(dir.path(), Some(5000), "http://127.0.0.1:1/");
    let engine = engine_with_user_timeout();
    engine.open_workspace(dir.path()).await.unwrap();

    let explain = engine
        .settings_explain(SettingsTarget::Item(req))
        .await
        .unwrap();

    assert_eq!(explain.effective.timeout_ms, 5000);
    assert_eq!(explain.sources.timeout_ms, SettingsLevel::Workspace);
    assert!(!explain.effective.verify_tls);
    assert_eq!(explain.sources.verify_tls, SettingsLevel::Folder(folder));
    assert!(explain.effective.follow_redirects);
    assert_eq!(explain.sources.follow_redirects, SettingsLevel::Default);
    assert_eq!(explain.effective.max_redirects, 10);
    assert_eq!(explain.sources.max_redirects, SettingsLevel::Default);
}

#[tokio::test]
async fn ac_08_c_d_request_override_wins_then_falls_back_to_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let base = slow_server(Duration::from_secs(1));
    let (_, req) = layered_workspace(dir.path(), Some(5000), &format!("{base}/slow"));
    let engine = engine_with_user_timeout();
    engine.open_workspace(dir.path()).await.unwrap();

    engine
        .edit_request(req, RequestEdit::Settings(settings(Some(100), None)))
        .await
        .unwrap();
    let explain = engine
        .settings_explain(SettingsTarget::Item(req))
        .await
        .unwrap();
    assert_eq!(explain.effective.timeout_ms, 100);
    assert_eq!(explain.sources.timeout_ms, SettingsLevel::Request(req));

    engine.save_request(req).await.unwrap();
    let err = engine
        .execute(req, Default::default(), CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "http.timeout");

    engine
        .edit_request(req, RequestEdit::Settings(RequestSettings::default()))
        .await
        .unwrap();
    let explain = engine
        .settings_explain(SettingsTarget::Item(req))
        .await
        .unwrap();
    assert_eq!(explain.effective.timeout_ms, 5000);
    assert_eq!(explain.sources.timeout_ms, SettingsLevel::Workspace);
}

#[tokio::test]
async fn ac_08_e_workspace_without_timeout_takes_user_layer() {
    let dir = tempfile::tempdir().unwrap();
    let (_, req) = layered_workspace(dir.path(), None, "http://127.0.0.1:1/");
    let engine = engine_with_user_timeout();
    engine.open_workspace(dir.path()).await.unwrap();

    let explain = engine
        .settings_explain(SettingsTarget::Item(req))
        .await
        .unwrap();

    assert_eq!(explain.effective.timeout_ms, 30_000);
    assert_eq!(explain.sources.timeout_ms, SettingsLevel::User);
}

// ---------- user settings file ----------

#[test]
fn ac_20_b_saved_user_settings_load_back_equal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let s = UserSettings {
        language: Some("en".into()),
        theme: Theme::Dark,
        editor_font_size: 14,
        defaults: RequestSettings {
            proxy: Some("http://127.0.0.1:3128".into()),
            timeout_ms: Some(200),
            ..RequestSettings::default()
        },
        ca_cert_path: Some("/etc/ssl/test-ca.pem".into()),
        display_limit_bytes: 1024 * 1024,
        ..UserSettings::default()
    };

    std::fs::write(&path, serde_json::to_vec_pretty(&s).unwrap()).unwrap();

    let on_disk: UserSettings = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(on_disk, s, "file is the settings as JSON");
    assert_eq!(Engine::load_user_settings(&path).unwrap(), s);
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["settings.json"], "no temp file left behind");
}

#[test]
fn missing_user_settings_file_gives_defaults() {
    let dir = tempfile::tempdir().unwrap();

    let s = Engine::load_user_settings(&dir.path().join("settings.json")).unwrap();

    assert_eq!(s, UserSettings::default());
    assert_eq!(s.editor_font_size, 13);
    assert_eq!(s.ui_zoom_pct, 100);
    assert_eq!(s.display_limit_bytes, 2_097_152);
    assert!(!s.allow_outside_workspace);
}

#[test]
fn ac_20_g_corrupt_user_settings_is_settings_parse_with_location() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, "{\n  \"theme\": Dark\n}\n").unwrap();

    let err = Engine::load_user_settings(&path).unwrap_err();

    assert_eq!(err.code(), "engine.settings_parse");
    let args = err.args();
    assert_eq!(args["path"], path.display().to_string());
    assert_eq!(args["line"], "2");
    assert!(args["column"].parse::<usize>().unwrap() > 0);
}
