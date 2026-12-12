//! Fixtures of the report tests: hand-built run reports with the numbers of the `Broken`
//! and `Shop` collections, and the `report-api` workspace (environment `Secure` with the
//! secret `token`, already trusted) on a local HTTP server for `send_json`.

use std::sync::Arc;

// The M3 builders and server, loaded once for the binary through `data_scope`.
use super::data_scope as m3;
use m3::{Reply, Server, collection, dead_base, environment, request, save_workspace, serve, var};
use sendrook_engine::{
    CancellationToken, Engine, EngineShared, MemoryStore, SecretStore, SharedOptions,
};
use sendrook_model::{
    Diagnostic, Id, Item, Request, RunItem, RunIteration, RunOutcome, RunReport, RunTargetInfo,
    RunTargetKind, RunTotals, Scripts, SecretScope, SendContext, TestResult, TestSource,
    TrustDecision, UntrustedScripts, Variable, Workspace,
};
use tempfile::TempDir;

// ---------------------------------------------------------------- hand-built reports

/// The secret value of `token` in environment `Secure`.
pub const SECRET: &str = "s3cret";

pub fn test(name: &str, passed: bool, error: Option<&str>, elapsed_us: u64) -> TestResult {
    TestResult {
        name: name.into(),
        passed,
        error: error.map(Into::into),
        source: TestSource::Script,
        owner: "request".into(),
        elapsed_us,
    }
}

pub fn diag(code: &str, message: &str) -> Diagnostic {
    Diagnostic::new(code, message)
}

/// A sent item of collection `collection`; the outcome follows `tests` and `error`.
pub fn item(
    collection: &str,
    name: &str,
    elapsed_us: u64,
    tests: Vec<TestResult>,
    error: Option<Diagnostic>,
) -> RunItem {
    let outcome = if error.is_some() {
        RunOutcome::Error
    } else if tests.iter().any(|t| !t.passed) {
        RunOutcome::Failed
    } else {
        RunOutcome::Passed
    };
    RunItem {
        request_id: Id::new(),
        name: name.into(),
        path: format!("{collection} / {name}"),
        method: "GET".into(),
        url: format!("http://127.0.0.1:1/{name}"),
        status: error.is_none().then_some(200),
        reason: error.is_none().then(|| "OK".into()),
        elapsed_us,
        outcome,
        response_headers: vec![],
        timing: None,
        tests,
        warnings: vec![],
        script_logs: vec![],
        sent: None,
        error,
    }
}

/// A one-iteration run of collection `name` that sent `items`, lasting 1.5 s.
pub fn report(name: &str, items: Vec<RunItem>) -> RunReport {
    let tests: Vec<&TestResult> = items.iter().flat_map(|i| &i.tests).collect();
    let count = |o: RunOutcome| items.iter().filter(|i| i.outcome == o).count() as u32;
    let totals = RunTotals {
        requests: items.len() as u32,
        passed: count(RunOutcome::Passed),
        failed: count(RunOutcome::Failed),
        errors: count(RunOutcome::Error),
        skipped: 0,
        tests: tests.len() as u32,
        tests_passed: tests.iter().filter(|t| t.passed).count() as u32,
        tests_failed: tests.iter().filter(|t| !t.passed).count() as u32,
    };
    RunReport {
        target: RunTargetInfo {
            kind: RunTargetKind::Collection,
            id: Id::new(),
            name: name.into(),
        },
        environment: Some("Staging".into()),
        iteration_count: 1,
        data_file: None,
        data_rows: 0,
        delay_ms: 0,
        stop_on_failure: false,
        request_ids: items.iter().map(|i| i.request_id).collect(),
        started_unix_ms: 1_797_089_405_000,
        finished_unix_ms: 1_797_089_406_500,
        duration_us: 1_500_000,
        iterations: vec![RunIteration {
            index: 0,
            data: Default::default(),
            duration_us: 1_500_000,
            items,
        }],
        totals,
        cancelled: false,
        stopped: false,
        error: None,
    }
}

/// `Broken`: 6 items, 3 tests (one failed) and 4 item errors.
pub fn broken() -> RunReport {
    let b = "Broken";
    report(
        b,
        vec![
            item(
                b,
                "Missing",
                12_000,
                vec![test(
                    "found",
                    false,
                    Some("expected response to have status code 200 but got 404"),
                    2_000,
                )],
                None,
            ),
            item(
                b,
                "Plain",
                3_000,
                vec![test(r#"ping < ok & "fast""#, true, None, 1_000)],
                None,
            ),
            item(
                b,
                "Down",
                500,
                vec![],
                Some(diag("http.connect", "connection refused")),
            ),
            item(
                b,
                "Early",
                0,
                vec![],
                Some(diag("script.error", "boom\u{1} it's > broken")),
            ),
            item(
                b,
                "Late",
                4_000,
                vec![test("first", true, None, 1_000)],
                Some(diag("script.error", "late\tline")),
            ),
            item(
                b,
                "Timeout",
                9_000,
                vec![],
                Some(diag("http.timeout", "timed out")),
            ),
        ],
    )
}

/// `Shop`: 4 passing items; `Stats` has no test.
pub fn shop() -> RunReport {
    let s = "Shop";
    report(
        s,
        vec![
            item(
                s,
                "Get customer",
                2_000,
                vec![test("customer ok", true, None, 100)],
                None,
            ),
            item(
                s,
                "List orders",
                2_000,
                vec![test("orders ok", true, None, 100)],
                None,
            ),
            item(s, "Stats", 2_000, vec![], None),
            item(
                s,
                "Create order",
                2_000,
                vec![test("created", true, None, 100)],
                None,
            ),
        ],
    )
}

// ---------------------------------------------------------------- report-api

const PING_POST: &str =
    r#"pm.test('ping < ok & "fast"', () => pm.expect(pm.response.text()).to.equal("ok"));"#;
const CUSTOMER_PRE: &str = r#"console.log("token " + pm.environment.get("token"));"#;

/// The session id `GET /session` sets in its `Set-Cookie` response header.
pub const SESSION_ID: &str = "sid-5ecret-v4lue";
/// Logs the `Set-Cookie` it got and names a failing test after it.
const SESSION_POST: &str = r#"const c = pm.response.headers.get("set-cookie");
console.log("cookie " + c);
pm.test("cookie " + c, () => pm.expect(c).to.equal("none"));"#;

/// The open `report-api` (trusted, environment `Secure` selected, `token` = `s3cret`)
/// and its server: `GET /plain` `ok`, `GET /binary` the bytes `00 ff`,
/// `GET /customers/acme` echoes the `x-token` it got in header `X-Seen-Token`,
/// `GET /session` sets cookie `sid` to [`SESSION_ID`].
pub struct ReportApi {
    _dir: TempDir,
    _data: TempDir,
    pub server: Server,
    pub engine: Engine,
    pub ping: Id,
    pub binary: Id,
    pub customer: Id,
    pub down: Id,
    pub session: Id,
}

fn scripted(mut r: Request, pre_request: &str, post_response: &str) -> Request {
    r.scripts = Scripts {
        pre_request: pre_request.into(),
        post_response: post_response.into(),
        ..Scripts::default()
    };
    r
}

fn secret_var(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

pub async fn report_api() -> ReportApi {
    let server = serve(|hit| match (hit.method.as_str(), hit.path()) {
        ("GET", "/plain") => Reply::ok().header("X-First", "1").header("X-Second", "2"),
        ("GET", "/binary") => Reply::new(200, vec![0x00, 0xff]),
        ("GET", "/customers/acme") => Reply::json(200, r#"{"id":"acme"}"#)
            .header("X-Seen-Token", &hit.header("x-token").unwrap_or_default()),
        ("GET", "/session") => {
            Reply::ok().header("Set-Cookie", &format!("sid={SESSION_ID}; Path=/"))
        }
        _ => Reply::new(404, ""),
    });
    let url = |path: &str| format!("{{{{baseUrl}}}}{path}");
    let ping = scripted(request("Ping", "GET", &url("/plain")), "", PING_POST);
    let mut binary = request("Binary", "GET", &url("/binary"));
    binary.settings.spill_bytes = Some(1);
    let mut customer = scripted(
        request("Get customer", "GET", &url("/customers/acme")),
        CUSTOMER_PRE,
        "",
    );
    customer.headers = vec![m3::kv("x-token", "{{token}}")];
    let down = request("Down", "GET", &format!("{}/plain", dead_base()));
    let session = scripted(
        request("Session", "GET", &url("/session")),
        "",
        SESSION_POST,
    );
    let api = collection(
        "Report API",
        [&ping, &binary, &customer, &down, &session]
            .into_iter()
            .map(|r| Item::Request(r.clone()))
            .collect(),
    );
    let secure = environment(
        "Secure",
        vec![var("baseUrl", &server.base), secret_var("token")],
    );
    let mut ws: Workspace = m3::workspace(vec![api]);
    ws.name = "report-api".into();
    ws.environments.push(secure.clone());

    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let data = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let engine = Engine::with_shared(
        EngineShared::new(SharedOptions {
            secret_store: Some(store as Arc<dyn SecretStore>),
            settings_path: Some(data.path().join("settings.json")),
            data_dir: Some(data.path().to_path_buf()),
            ..SharedOptions::default()
        })
        .unwrap(),
    );
    engine.open_workspace(dir.path()).await.unwrap();
    engine.select_environment(Some(secure.id)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: secure.id },
            "token".into(),
            SECRET.into(),
        )
        .await
        .unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    ReportApi {
        _dir: dir,
        _data: data,
        server,
        engine,
        ping: ping.id,
        binary: binary.id,
        customer: customer.id,
        down: down.id,
        session: session.id,
    }
}

/// A send context running the scripts of the trusted workspace.
pub fn run_ctx() -> SendContext {
    SendContext {
        untrusted_scripts: UntrustedScripts::Run,
        ..SendContext::default()
    }
}

impl ReportApi {
    /// The `sendrook.send/1` document of sending `id`.
    pub async fn send_json(&self, id: Id) -> serde_json::Value {
        self.engine
            .send_json(id, run_ctx(), CancellationToken::new())
            .await
            .unwrap()
    }
}

/// Keys of JSON object `value`, in order.
pub fn keys(value: &serde_json::Value) -> Vec<&str> {
    value
        .as_object()
        .unwrap_or_else(|| panic!("not an object: {value}"))
        .keys()
        .map(String::as_str)
        .collect()
}
