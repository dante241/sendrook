//! `sendrook mock`: a mock server of a spec or a collection's examples on
//! `127.0.0.1`, one output line per event until Ctrl-C.

use std::collections::BTreeMap;
use std::env;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::thread;

use sendrook_engine::i18n::Translator;
use sendrook_engine::{Engine, EngineError, OwnWrites};
use sendrook_load::parse_error_rate;
use sendrook_mock::Mocks;
use sendrook_mock::report as lines;
use sendrook_model::{
    Diagnostic, Id, MOCK_DEFAULT_PORT, MockDef, MockEvent, MockHit, MockHitSource, MockInfo,
    MockKnobs, MockSource,
};

use super::{Format, MANIFEST, block_on, cancel_on_ctrlc, cli_engine};
use crate::run::out_line;

/// Exit code of a mock that could not start.
const EXIT_START: u8 = 2;

#[derive(clap::Args)]
#[command(group = clap::ArgGroup::new("source").args(["spec_path", "collection"]).required(true).multiple(true))]
pub struct MockArgs {
    spec_path: Option<PathBuf>,
    #[arg(long, value_name = "NAME_OR_ID")]
    collection: Option<String>,
    #[arg(long, value_name = "PORT", default_value_t = MOCK_DEFAULT_PORT)]
    port: u16,
    // Text, so that a bad value is `mock.invalid_knobs` rather than a clap error.
    #[arg(long, value_name = "MS", allow_hyphen_values = true)]
    latency: Option<String>,
    #[arg(long, value_name = "PCT", allow_hyphen_values = true)]
    error_rate: Option<String>,
    #[arg(long, value_name = "N")]
    seed: Option<u64>,
    #[arg(long, value_enum, default_value_t = Format::Human)]
    format: Format,
}

pub fn mock(t: &Translator, args: MockArgs) -> ExitCode {
    let cancel = cancel_on_ctrlc();
    let json = args.format == Format::Json;
    let (engine, def) = match prepare(&args) {
        Ok(ready) => ready,
        Err(e) => return start_error(t, json, &e),
    };
    let mocks = Mocks::new();
    engine.set_own_writes(Some(Arc::clone(&mocks) as Arc<dyn OwnWrites>));
    let info = match mocks.mock_start_blocking(&engine, def) {
        Ok(info) => info,
        Err(e) => return start_error(t, json, &e.diagnostic()),
    };
    let id = info.id;
    out_line(listening(t, json, &info));
    // Subscribed after the start, so its own `Changed` is not a reload line.
    let mut events = mocks.subscribe_mocks();
    let stopped = thread::scope(|s| {
        s.spawn(|| {
            loop {
                match events.blocking_recv() {
                    Ok(MockEvent::Traffic { hit }) if hit.mock == id => {
                        out_line(hit_line(t, json, &hit));
                    }
                    Ok(MockEvent::Changed { info }) if info.id == id => {
                        // The stop is the last event of the mock: every hit is out.
                        if !info.running {
                            return;
                        }
                        out_line(reload(t, json, &info));
                    }
                    // A lag drops the oldest events only, never the stop; the channel
                    // cannot close while `mocks` lives (`tokio`, which names the
                    // error variants, is no dependency of the CLI).
                    Ok(_) | Err(_) => {}
                }
            }
        });
        block_on(cancel.cancelled());
        block_on(mocks.mock_stop(&engine, id))
    });
    if let Err(e) = stopped {
        return start_error(t, json, &e.diagnostic());
    }
    out_line(if json {
        lines::mock_stopped_json().to_string()
    } else {
        t.message("cli-mock-stopped", &BTreeMap::new())
    });
    ExitCode::SUCCESS
}

/// The engine with the workspace open, and the mock of `args`.
fn prepare(args: &MockArgs) -> Result<(Engine, MockDef), Diagnostic> {
    let knobs = MockKnobs {
        latency_ms: match &args.latency {
            Some(text) => text.parse().map_err(|_| invalid_knobs("latency_ms"))?,
            None => 0,
        },
        error_rate: match &args.error_rate {
            Some(text) => parse_error_rate(text).map_err(|_| invalid_knobs("error_rate"))?,
            None => 0.0,
        },
    };
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let spec = args.spec_path.as_ref().map(|p| real_path(&cwd.join(p)));
    let start = spec.as_deref().and_then(Path::parent).unwrap_or(&cwd);
    let root = start
        .ancestors()
        .find(|d| d.join(MANIFEST).is_file())
        .ok_or_else(|| EngineError::NoWorkspace.diagnostic())?
        .to_path_buf();
    let engine_err = |e: EngineError| e.diagnostic();
    let (engine, _) = cli_engine(Vec::new()).map_err(engine_err)?;
    let tree = block_on(engine.open_workspace(&root))
        .map_err(engine_err)?
        .tree;
    let collection = match &args.collection {
        Some(name_or_id) => {
            let by_id = name_or_id.parse::<Id>().ok();
            let found = tree
                .nodes
                .iter()
                .find(|n| Some(n.id) == by_id)
                .or_else(|| tree.nodes.iter().find(|n| n.name == *name_or_id))
                .ok_or_else(|| not_found(name_or_id))?;
            Some((found.id, found.name.clone()))
        }
        None => None,
    };
    let (source, name) = match (spec, &collection) {
        (Some(spec), _) => {
            let name = spec
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // Outside the root stays absolute: the engine refuses it as `spec.path_invalid`.
            let path = match spec.strip_prefix(&root) {
                Ok(rel) => rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/"),
                Err(_) => spec.display().to_string(),
            };
            (MockSource::Spec { path }, name)
        }
        (None, Some((id, name))) => (MockSource::Collection { id: *id }, name.clone()),
        (None, None) => unreachable!("clap requires SPEC_PATH or --collection"),
    };
    let def = MockDef {
        id: Id::new(),
        name,
        source,
        port: args.port,
        knobs,
        seed: args.seed,
        collection: collection
            .filter(|_| args.spec_path.is_some())
            .map(|(id, _)| id),
    };
    Ok((engine, def))
}

/// `path` with symlinks and `..` resolved; a missing file through its folder, so that
/// the engine reports it as `spec.not_found`.
fn real_path(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| {
        match (
            path.parent().and_then(|p| dunce::canonicalize(p).ok()),
            path.file_name(),
        ) {
            (Some(dir), Some(name)) => dir.join(name),
            _ => path.to_path_buf(),
        }
    })
}

fn invalid_knobs(field: &'static str) -> Diagnostic {
    EngineError::MockInvalidKnobs { field }.diagnostic()
}

/// `engine.not_found` of a `--collection` value that is neither an id nor a name.
fn not_found(value: &str) -> Diagnostic {
    let args = BTreeMap::from([("id".to_owned(), value.to_owned())]);
    let message = Translator::new("en").error("engine.not_found", &args);
    Diagnostic {
        code: "engine.not_found".into(),
        args,
        message,
    }
}

/// The `error` JSON line or `error[<code>]` on stderr; exit 2.
fn start_error(t: &Translator, json: bool, e: &Diagnostic) -> ExitCode {
    if json {
        out_line(lines::mock_diagnostic_error_json(e));
    } else {
        eprintln!("error[{}]: {}", e.code, t.diagnostic(e));
    }
    ExitCode::from(EXIT_START)
}

fn args<const N: usize>(pairs: [(&str, String); N]) -> BTreeMap<String, String> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn listening(t: &Translator, json: bool, info: &MockInfo) -> String {
    if json {
        return lines::mock_listening_json(info).to_string();
    }
    let a = args([
        ("url", info.url.clone()),
        ("operations", info.operations.to_string()),
        ("examples", info.examples.to_string()),
    ]);
    t.message("cli-mock-listening", &a)
}

fn hit_line(t: &Translator, json: bool, hit: &MockHit) -> String {
    if json {
        return lines::mock_hit_json(hit).to_string();
    }
    let a = args([
        ("method", hit.method.clone()),
        ("path", hit.path.clone()),
        ("status", hit.status.to_string()),
        ("source", source_label(t, &hit.source)),
        ("ms", hit.ms.to_string()),
    ]);
    t.message("cli-mock-hit", &a)
}

fn source_label(t: &Translator, source: &MockHitSource) -> String {
    let id = match source {
        MockHitSource::Example { name } => {
            return t.message("cli-mock-source-example", &args([("name", name.clone())]));
        }
        MockHitSource::SpecExample => "cli-mock-source-spec-example",
        MockHitSource::Generated => "cli-mock-source-generated",
        MockHitSource::Injected => "cli-mock-source-injected",
        MockHitSource::NoRoute => "cli-mock-source-no-route",
        MockHitSource::MethodNotAllowed => "cli-mock-source-method-not-allowed",
        MockHitSource::NoResponse => "cli-mock-source-no-response",
        MockHitSource::Preflight => "cli-mock-source-preflight",
    };
    t.message(id, &BTreeMap::new())
}

fn reload(t: &Translator, json: bool, info: &MockInfo) -> String {
    if json {
        return lines::mock_reload_json(info).to_string();
    }
    match &info.error {
        Some(e) => t.message(
            "cli-mock-reload-failed",
            &args([("error", t.diagnostic(e))]),
        ),
        None => {
            let a = args([
                ("operations", info.operations.to_string()),
                ("examples", info.examples.to_string()),
            ]);
            t.message("cli-mock-reload", &a)
        }
    }
}
