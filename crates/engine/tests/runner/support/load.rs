//! The load tests' view of the shared `load-api` fixture (`support::load_fx`, the file of
//! the acceptance suite): items and environments looked up by name, the load drivers and
//! the helpers that read their events.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::future::Future;
use std::ops::Deref;
use std::path::Path;
use std::time::Instant;

use super::data_scope as m3;
use super::load_fx::{Lx, load_fx};
use m3::Hit;
use sendrook_engine::{CancellationToken, EngineError, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Diagnostic, Id, Item, LoadConfig, LoadEvent, LoadOptions, LoadReport, LoadThresholds,
    SendContext,
};

pub use super::load_fx::{REMOTE_HOST, ticks};

/// The open `load-api` (see [`load_fx`]).
pub struct LoadApi(Lx);

impl Deref for LoadApi {
    type Target = Lx;

    fn deref(&self) -> &Lx {
        &self.0
    }
}

/// `load-api`, trusted, `Local` selected, `token` = `s3cret`.
pub async fn load_api() -> LoadApi {
    LoadApi(load_fx().await)
}

impl LoadApi {
    pub fn env(&self, name: &str) -> Id {
        let env = self.ws.environments.iter().find(|e| e.name == name);
        env.unwrap_or_else(|| panic!("no environment {name}")).id
    }

    /// Id of the request or folder `name`, at any depth.
    pub fn id(&self, name: &str) -> Id {
        fn walk(items: &[Item], name: &str) -> Option<Id> {
            items.iter().find_map(|i| match i {
                Item::Request(r) => (r.name == name).then_some(r.id),
                Item::Folder(f) if f.name == name => Some(f.id),
                Item::Folder(f) => walk(&f.items, name),
            })
        }
        let found = self
            .ws
            .collections
            .iter()
            .find_map(|c| walk(&c.items, name));
        found.unwrap_or_else(|| panic!("no item {name}"))
    }

    /// The server's requests on `path`, in arrival order.
    pub fn hits(&self, path: &str) -> Vec<Hit> {
        m3::hits_on(&self.server, path)
    }

    /// Runs a load test of item `name` while `driver` reads its events; returns the result,
    /// the instant `load_test` returned, and what `driver` returned.
    pub async fn drive_with<T, F: Future<Output = T>>(
        &self,
        name: &str,
        options: LoadOptions,
        cancel: CancellationToken,
        driver: impl FnOnce(mpsc::Receiver<LoadEvent>) -> F,
    ) -> (Result<LoadReport, EngineError>, Instant, T) {
        let (tx, rx) = mpsc::channel(4096);
        let target = sendrook_model::RunTarget::Item(self.id(name));
        let run = async {
            let result = self.engine.load_test(target, options, tx, cancel).await;
            (result, Instant::now())
        };
        let ((result, returned), out) = tokio::join!(run, driver(rx));
        (result, returned, out)
    }

    /// Runs a load test of item `name`; returns the result and every event, in order.
    pub async fn drive(
        &self,
        name: &str,
        options: LoadOptions,
    ) -> (Result<LoadReport, EngineError>, Vec<LoadEvent>) {
        let collect = |mut rx: mpsc::Receiver<LoadEvent>| async move {
            let mut events = Vec::new();
            while let Some(e) = rx.recv().await {
                events.push(e);
            }
            events
        };
        let (result, _, events) =
            (self.drive_with(name, options, CancellationToken::new(), collect)).await;
        (result, events)
    }

    /// Runs a load test of item `name` and expects a report.
    pub async fn report(&self, name: &str, options: LoadOptions) -> LoadReport {
        self.drive(name, options).await.0.expect("load test failed")
    }

    /// Files under `<data dir>/cookies` with their bytes.
    pub fn jar_files(&self) -> BTreeMap<String, Vec<u8>> {
        let dir = self.data.path().join("cookies");
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return BTreeMap::new();
        };
        let read = |p: &Path| std::fs::read(p).unwrap();
        (entries.map(|e| e.unwrap().path()))
            .map(|p| (p.display().to_string(), read(&p)))
            .collect()
    }
}

/// `LoadConfig` within the caps.
pub fn config(vus: u32, rps: Option<u32>, duration_ms: u64, ramp_up_ms: u64) -> LoadConfig {
    LoadConfig {
        vus,
        rps,
        duration_ms,
        ramp_up_ms,
        no_limits: false,
    }
}

/// Options of `config`, no thresholds, no folders, the default send context.
pub fn with_config(config: LoadConfig) -> LoadOptions {
    LoadOptions {
        config,
        thresholds: LoadThresholds::default(),
        folders: vec![],
        context: SendContext::default(),
    }
}

/// `vus` users at `rps` for `duration_ms`, no ramp-up.
pub fn opts(vus: u32, rps: Option<u32>, duration_ms: u64) -> LoadOptions {
    with_config(config(vus, rps, duration_ms, 0))
}

/// Codes of `warnings` equal to `code`, counted.
pub fn count(warnings: &[Diagnostic], code: &str) -> usize {
    warnings.iter().filter(|w| w.code == code).count()
}

/// The `Started` warnings of `events` (panics when there is no `Started`).
pub fn started_warnings(events: &[LoadEvent]) -> Vec<Diagnostic> {
    events
        .iter()
        .find_map(|e| match e {
            LoadEvent::Started { warnings, .. } => Some(warnings.clone()),
            _ => None,
        })
        .expect("no Started event")
}

/// `(name, value)` of every header of `hit` (names lower-cased), except `cookie`.
pub fn header_set(hit: &Hit) -> std::collections::BTreeSet<(String, String)> {
    (hit.headers.iter())
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .filter(|(k, _)| k != "cookie")
        .collect()
}

/// The `sid` values of the `Cookie` header of `hit`.
pub fn sids(hit: &Hit) -> Vec<String> {
    let cookie = hit.header("cookie").unwrap_or_default();
    (cookie.split(';').map(str::trim))
        .filter_map(|p| p.strip_prefix("sid="))
        .map(str::to_owned)
        .collect()
}
