//! `sendrook` command-line client: a thin shell over `sendrook-engine`.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::future::Future;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll, Wake};

use anyhow::Context;
use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use sendrook_engine::i18n::Translator;
use sendrook_engine::report;
use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, ExecutionResult, FallbackStore,
    KeyringStore, SecretStore, SharedOptions, UnavailableStore, read_env_file,
};
use sendrook_model::{
    Diagnostic, EnvironmentSelection, ExportFormat, HttpVersion, Id, ImportFormat, ImportItem,
    ImportItemKind, ImportSource, NetworkSettings, ParentRef, ProxyMode, RequestKind, Response,
    ResponseBody, SendContext, SnippetLang, TestResult, Timing, UntrustedScripts, Variables,
};

mod load;
mod mock;
mod rpc;
mod run;

/// Help texts are set from `locales/<lang>/cli.ftl` in `command`.
#[derive(Parser)]
#[command(name = "sendrook", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Init {
        dir: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
    Send(SendArgs),
    Run(run::RunArgs),
    Load(load::LoadArgs),
    Import(ImportArgs),
    Export(ExportArgs),
    Mock(mock::MockArgs),
}

#[derive(clap::Args)]
struct ImportArgs {
    #[arg(required = true, num_args = 1..)]
    paths: Vec<PathBuf>,
    #[arg(long, value_name = "DIR")]
    workspace: PathBuf,
    #[arg(long)]
    dry_run: bool,
}

#[derive(clap::Args)]
struct ExportArgs {
    path: PathBuf,
    #[arg(long = "as", value_name = "ID", value_parser = export_ids())]
    format: String,
    #[arg(long, value_name = "NAME_OR_ID")]
    env: Option<String>,
    #[arg(short = 'o', value_name = "FILE")]
    output: Option<PathBuf>,
}

#[derive(clap::Args)]
struct SendArgs {
    file: PathBuf,
    #[arg(short = 'i', long)]
    include: bool,
    #[arg(long)]
    timing: bool,
    #[arg(long, value_name = "NAME_OR_ID")]
    env: Option<String>,
    // Parser replaced in `command` to get a translated error.
    #[arg(long = "var", value_name = "KEY=VALUE", value_parser = var_parser(String::new()))]
    vars: Vec<(String, String)>,
    #[arg(long, value_name = "PATH")]
    env_file: Option<PathBuf>,
    #[arg(long)]
    strict: bool,
    #[arg(long, value_name = "FILE")]
    cookie_jar: Option<PathBuf>,
    #[arg(long, value_name = "PATH")]
    cacert: Vec<String>,
    #[arg(long, value_enum, default_value_t = Format::Human)]
    format: Format,
    #[arg(long)]
    trust: bool,
}

/// What `send` prints on stdout: the raw body, or one `sendrook.send/1` document.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Human,
    Json,
}

/// Why the command did not finish normally; mapped to an exit code in `main`.
enum Failure {
    Engine(EngineError),
    Output(anyhow::Error),
    /// The `--cookie-jar` file could not be read or written.
    CookieJar(PathBuf, io::Error),
    Cancelled,
    /// Some import source could not be read, or nothing was importable; each
    /// source error is already on stderr.
    ImportIncomplete,
    /// The error is already in the printed JSON document.
    Reported,
}

/// Code printed when writing the response fails (not an engine error).
const CLI_IO: &str = "cli.io";
/// Code printed when the `--cookie-jar` file cannot be read or written.
const CLI_COOKIE_JAR: &str = "cli.cookie_jar";
/// Manifest file marking a workspace root (as found by `open_request_file`).
const MANIFEST: &str = "sendrook.yaml";
/// `--as` ids of the collection exports.
const COLLECTION_FORMATS: [(&str, ExportFormat); 3] = [
    ("postman", ExportFormat::Postman),
    ("har", ExportFormat::Har),
    ("openapi3", ExportFormat::Openapi3),
];

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().collect();
    let t = Translator::new(&language(&args));
    let matches = command(&t).get_matches_from(args);
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let result = match cli.command {
        Command::Init { dir, name } => init(&dir, name),
        Command::Send(args) => send(&t, args),
        Command::Run(args) => return run::run(&t, args),
        Command::Load(args) => return load::load(&t, args),
        Command::Import(args) => import(&t, args),
        Command::Export(args) => export(&t, args),
        Command::Mock(args) => return mock::mock(&t, args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Engine(e)) => {
            if let EngineError::Strict { warnings } = &e {
                print_warnings(&t, warnings);
            }
            eprintln!("error[{}]: {}", e.code(), t.error(e.code(), &e.args()));
            ExitCode::from(1)
        }
        Err(Failure::Output(e)) => {
            let args = BTreeMap::from([("message".to_owned(), format!("{e:#}"))]);
            eprintln!("error[{CLI_IO}]: {}", t.error(CLI_IO, &args));
            ExitCode::from(1)
        }
        Err(Failure::CookieJar(path, e)) => {
            let args = BTreeMap::from([
                ("path".to_owned(), path.display().to_string()),
                ("message".to_owned(), e.to_string()),
            ]);
            eprintln!(
                "error[{CLI_COOKIE_JAR}]: {}",
                t.error(CLI_COOKIE_JAR, &args)
            );
            ExitCode::from(1)
        }
        Err(Failure::Cancelled) => {
            eprintln!("{}", t.message("cli-cancelled", &BTreeMap::new()));
            ExitCode::from(130)
        }
        Err(Failure::ImportIncomplete | Failure::Reported) => ExitCode::from(1),
    }
}

/// Language tag for messages: `--lang` > `LC_ALL` > `LANG` > `en`; empty values
/// are skipped. Read before parsing so that help and parse errors are translated.
fn language(args: &[OsString]) -> String {
    let mut words = args.iter().skip(1).map(|a| a.to_string_lossy());
    let mut flag = None;
    while let Some(word) = words.next() {
        if word == "--" {
            break;
        }
        if word == "--lang" {
            flag = words.next().map(|v| v.into_owned());
        } else if let Some(value) = word.strip_prefix("--lang=") {
            flag = Some(value.to_owned());
        }
    }
    flag.into_iter()
        .chain(
            ["LC_ALL", "LANG"]
                .into_iter()
                .filter_map(|var| env::var(var).ok()),
        )
        .find(|tag| !tag.is_empty())
        .unwrap_or_else(|| "en".to_owned())
}

/// The clap command with help texts, headings and built-in flags translated.
fn command(t: &Translator) -> clap::Command {
    let m = |id: &str| t.message(id, &BTreeMap::new());
    let template = |section: &str, heading: &str| {
        format!(
            "{{about-with-newline}}\n{} {{usage}}\n\n{}:\n{{{section}}}\n\n{}:\n{{options}}\n",
            m("cli-usage"),
            m(heading),
            m("cli-heading-options"),
        )
    };
    let subcommand = template("positionals", "cli-heading-arguments");
    Cli::command()
        .about(m("cli-about"))
        .help_template(template("subcommands", "cli-heading-commands"))
        .disable_help_flag(true)
        .disable_version_flag(true)
        .disable_help_subcommand(true)
        .arg(
            Arg::new("help")
                .short('h')
                .long("help")
                .global(true)
                .action(ArgAction::Help)
                .help(m("cli-help")),
        )
        .arg(
            Arg::new("version")
                .short('V')
                .long("version")
                .action(ArgAction::Version)
                .help(m("cli-version")),
        )
        .arg(
            Arg::new("lang")
                .long("lang")
                .global(true)
                .value_name("TAG")
                .help(m("cli-lang")),
        )
        .mut_subcommand("init", |c| {
            c.about(m("cli-init-about"))
                .help_template(&subcommand)
                .mut_arg("dir", |a| a.help(m("cli-init-dir")))
                .mut_arg("name", |a| a.help(m("cli-init-name")))
        })
        .mut_subcommand("send", |c| {
            c.about(m("cli-send-about"))
                .help_template(&subcommand)
                .mut_arg("file", |a| a.help(m("cli-send-file")))
                .mut_arg("include", |a| a.help(m("cli-send-include")))
                .mut_arg("timing", |a| a.help(m("cli-send-timing")))
                .mut_arg("env", |a| a.help(m("cli-send-env")))
                .mut_arg("vars", |a| {
                    a.help(m("cli-send-var"))
                        .value_parser(var_parser(m("cli-send-var-invalid")))
                })
                .mut_arg("env_file", |a| a.help(m("cli-send-env-file")))
                .mut_arg("strict", |a| a.help(m("cli-send-strict")))
                .mut_arg("cookie_jar", |a| a.help(m("cli-send-cookie-jar")))
                .mut_arg("cacert", |a| a.help(m("cli-send-cacert")))
                .mut_arg("format", |a| a.help(m("cli-format")))
                .mut_arg("trust", |a| a.help(m("cli-send-trust")))
        })
        .mut_subcommand("import", |c| {
            c.about(m("cli-help-import"))
                .help_template(&subcommand)
                .mut_arg("paths", |a| a.help(m("cli-import-paths")))
                .mut_arg("workspace", |a| a.help(m("cli-import-workspace")))
                .mut_arg("dry_run", |a| a.help(m("cli-import-dry-run")))
        })
        .mut_subcommand("export", |c| {
            c.about(m("cli-help-export"))
                .help_template(&subcommand)
                .mut_arg("path", |a| a.help(m("cli-export-path")))
                .mut_arg("format", |a| a.help(m("cli-export-as")))
                .mut_arg("env", |a| a.help(m("cli-export-env")))
                .mut_arg("output", |a| a.help(m("cli-export-output")))
        })
        .mut_subcommand("run", |c| {
            c.about(m("cli-run-about"))
                .help_template(&subcommand)
                .mut_arg("path", |a| a.help(m("cli-run-path")))
                .mut_arg("env", |a| a.help(m("cli-run-env")))
                .mut_arg("iterations", |a| a.help(m("cli-run-iterations")))
                .mut_arg("data", |a| a.help(m("cli-run-data")))
                .mut_arg("delay_request", |a| a.help(m("cli-run-delay-request")))
                .mut_arg("bail", |a| a.help(m("cli-run-bail")))
                .mut_arg("folder", |a| a.help(m("cli-run-folder")))
                .mut_arg("trust", |a| a.help(m("cli-run-trust")))
                .mut_arg("reporter", |a| a.help(m("cli-run-reporter")))
                .mut_arg("reporter_junit_export", |a| {
                    a.help(m("cli-run-reporter-junit-export"))
                })
                .mut_arg("reporter_json_export", |a| {
                    a.help(m("cli-run-reporter-json-export"))
                })
                .mut_arg("reporter_html_export", |a| {
                    a.help(m("cli-run-reporter-html-export"))
                })
                .mut_arg("format", |a| a.help(m("cli-format")))
        })
        .mut_subcommand("load", |c| {
            c.about(m("cli-load-about"))
                .help_template(&subcommand)
                .mut_arg("path", |a| a.help(m("cli-load-path")))
                .mut_arg("folder", |a| a.help(m("cli-load-folder")))
                .mut_arg("env", |a| a.help(m("cli-load-env")))
                .mut_arg("vars", |a| {
                    a.help(m("cli-load-var"))
                        .value_parser(var_parser(m("cli-send-var-invalid")))
                })
                .mut_arg("env_file", |a| a.help(m("cli-load-env-file")))
                .mut_arg("vus", |a| a.help(m("cli-load-vus")))
                .mut_arg("rps", |a| a.help(m("cli-load-rps")))
                .mut_arg("duration", |a| a.help(m("cli-load-duration")))
                .mut_arg("ramp_up", |a| a.help(m("cli-load-ramp-up")))
                .mut_arg("no_limits", |a| a.help(m("cli-load-no-limits")))
                .mut_arg("max_error_rate", |a| a.help(m("cli-load-max-error-rate")))
                .mut_arg("max_p95", |a| a.help(m("cli-load-max-p95")))
                .mut_arg("reporter", |a| a.help(m("cli-load-reporter")))
                .mut_arg("reporter_json_export", |a| {
                    a.help(m("cli-load-reporter-json-export"))
                })
                .mut_arg("reporter_html_export", |a| {
                    a.help(m("cli-load-reporter-html-export"))
                })
                .mut_arg("format", |a| a.help(m("cli-format")))
        })
        .mut_subcommand("mock", |c| {
            c.about(m("cli-mock-about"))
                .help_template(&subcommand)
                .mut_arg("spec_path", |a| a.help(m("cli-mock-spec-path")))
                .mut_arg("collection", |a| a.help(m("cli-mock-collection")))
                .mut_arg("port", |a| a.help(m("cli-mock-port")))
                .mut_arg("latency", |a| a.help(m("cli-mock-latency")))
                .mut_arg("error_rate", |a| a.help(m("cli-mock-error-rate")))
                .mut_arg("seed", |a| a.help(m("cli-mock-seed")))
                .mut_arg("format", |a| a.help(m("cli-format")))
        })
}

/// `--as` values: every snippet language id, then the collection formats.
fn export_ids() -> clap::builder::PossibleValuesParser {
    SnippetLang::ALL
        .iter()
        .map(|l| l.id())
        .chain(COLLECTION_FORMATS.map(|(id, _)| id))
        .collect::<Vec<_>>()
        .into()
}

/// Runs `f` to completion on this thread; the engine's work runs on its own runtime.
fn block_on<F: Future>(f: F) -> F::Output {
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = TaskContext::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

/// Imports every item of every readable source among `args.paths` (files and folders)
/// into the workspace `args.workspace` and prints one line per source; `--dry-run`
/// only prints them. A source that cannot be read is reported on stderr and the
/// others are still imported. Warnings go to stderr: the batch's before committing,
/// then those only the commit found.
fn import(t: &Translator, args: ImportArgs) -> Result<(), Failure> {
    let (secret_store, unlock) = secret_options(&args.workspace.join(MANIFEST));
    let shared = EngineShared::new(SharedOptions {
        secret_store,
        ..SharedOptions::default()
    })
    .map_err(Failure::Engine)?;
    let engine = Engine::with_shared(shared);
    block_on(engine.open_workspace(&args.workspace)).map_err(Failure::Engine)?;
    if let Some(passphrase) = unlock {
        engine
            .secret_unlock_blocking(passphrase)
            .map_err(Failure::Engine)?;
    }
    let batch = block_on(engine.import_preview_paths(args.paths)).map_err(Failure::Engine)?;
    print_warnings(t, &batch.warnings);
    let mut previewed = batch.warnings.clone();
    let mut include = Vec::new();
    let mut failed = false;
    for source in &batch.sources {
        if let Some(e) = &source.error {
            failed = true;
            eprintln!(
                "error[{}]: {}: {}",
                e.code,
                source.path,
                t.error(&e.code, &e.detail)
            );
            continue;
        }
        print_warnings(t, &source.warnings);
        previewed.extend(source.warnings.iter().cloned());
        include.extend(source.items.iter().map(|i| i.key.clone()));
        println!("{}", t.message("cli-import-source", &source_counts(source)));
    }
    if include.is_empty() {
        return Err(Failure::ImportIncomplete);
    }
    if !args.dry_run {
        let revision = block_on(engine.environments())
            .map_err(Failure::Engine)?
            .revision;
        let report =
            block_on(engine.import_commit(batch.id, ParentRef::Workspace, include, revision))
                .map_err(Failure::Engine)?;
        print_warnings(t, &commit_added(&previewed, &report.warnings));
    }
    if failed {
        return Err(Failure::ImportIncomplete);
    }
    Ok(())
}

/// Arguments of `cli-import-source` for a readable `source`.
fn source_counts(source: &ImportSource) -> BTreeMap<String, String> {
    let format = source.format.map_or("", format_id).to_owned();
    let items = &source.items;
    let kind = |k: ImportItemKind| items.iter().filter(|i| i.kind == k).count();
    let sum = |f: fn(&ImportItem) -> u32| items.iter().map(f).sum::<u32>();
    BTreeMap::from(
        [
            ("name", source.name.clone()),
            ("format", format),
            ("collections", kind(ImportItemKind::Collection).to_string()),
            ("folders", sum(|i| i.folders).to_string()),
            ("requests", sum(|i| i.requests).to_string()),
            (
                "environments",
                kind(ImportItemKind::Environment).to_string(),
            ),
            ("examples", source.examples.to_string()),
        ]
        .map(|(k, v)| (k.to_owned(), v)),
    )
}

/// The id of `format` (as serialized).
fn format_id(format: ImportFormat) -> &'static str {
    match format {
        ImportFormat::PostmanCollection => "postman_collection",
        ImportFormat::PostmanEnvironment => "postman_environment",
        ImportFormat::PostmanGlobals => "postman_globals",
        ImportFormat::Insomnia4 => "insomnia4",
        ImportFormat::Insomnia5 => "insomnia5",
        ImportFormat::OpenApi3 => "open_api3",
        ImportFormat::Curl => "curl",
        ImportFormat::Bruno => "bruno",
        ImportFormat::Har => "har",
        ImportFormat::Swagger2 => "swagger2",
        ImportFormat::Plugin => "plugin",
    }
}

/// Exports the item at `args.path`: a request as a code snippet, a collection or
/// folder as a Postman collection, HAR or OpenAPI 3 document; to `-o` or stdout.
fn export(t: &Translator, args: ExportArgs) -> Result<(), Failure> {
    let engine = Engine::new().map_err(Failure::Engine)?;
    let id = engine.open_item_path(&args.path).map_err(Failure::Engine)?;
    let Some(lang) = SnippetLang::ALL.into_iter().find(|l| l.id() == args.format) else {
        // A collection format (the parser admits nothing else).
        let format = COLLECTION_FORMATS
            .iter()
            .find(|(id, _)| *id == args.format)
            .map_or(ExportFormat::Postman, |&(_, f)| f);
        if let Some(path) = args.output {
            let saved =
                block_on(engine.export_items_to(id, format, path)).map_err(Failure::Engine)?;
            print_warnings(t, &saved.warnings);
            let path = BTreeMap::from([("path".to_owned(), saved.path)]);
            eprintln!("{}", t.message("cli-export-written", &path));
            return Ok(());
        }
        let exported = block_on(engine.export_items(id, format)).map_err(Failure::Engine)?;
        print_warnings(t, &exported.warnings);
        return print_text(&exported.text, None);
    };
    let env = match &args.env {
        Some(name) => engine
            .find_environment_blocking(name)
            .map(EnvironmentSelection::Id)
            .map_err(Failure::Engine)?,
        None => EnvironmentSelection::Active,
    };
    let snippet = block_on(engine.export_snippet(id, lang, env)).map_err(Failure::Engine)?;
    print_warnings(t, &snippet.warnings);
    print_text(&snippet.text, args.output.as_deref())
}

/// `text` with exactly one trailing newline, to `output` or stdout.
fn print_text(text: &str, output: Option<&Path>) -> Result<(), Failure> {
    let text = format!("{}\n", text.trim_end_matches('\n'));
    match output {
        Some(path) => fs::write(path, text).with_context(|| path.display().to_string()),
        None => io::stdout()
            .lock()
            .write_all(text.as_bytes())
            .map_err(Into::into),
    }
    .map_err(Failure::Output)
}

fn init(dir: &Path, name: Option<String>) -> Result<(), Failure> {
    let name = name.unwrap_or_else(|| default_name(dir));
    EngineShared::new(SharedOptions {
        settings_path: settings_path(),
        ..SharedOptions::default()
    })
    .and_then(|shared| Engine::with_shared(shared).create_workspace_blocking(dir, &name))
    .map_err(Failure::Engine)?;
    Ok(())
}

/// The user settings file the desktop app uses too (trust recorded by `init` holds for
/// `send`): `settings.json` in `SENDROOK_DATA_DIR`, else in the app's data folder.
/// `None` (settings in memory) when no data folder can be located.
fn settings_path() -> Option<PathBuf> {
    let dir = match env::var_os("SENDROOK_DATA_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => sendrook_engine::default_data_dir(sendrook_engine::APP_IDENTIFIER)?,
    };
    // A folder that cannot be made shows up as the settings write error.
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("settings.json"))
}

/// Last component of the absolute `dir` (so `.` names the workspace after the cwd).
fn default_name(dir: &Path) -> String {
    std::path::absolute(dir)
        .ok()
        .and_then(|abs| abs.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "workspace".to_owned())
}

/// `KEY=VALUE` split at the first `=`; an empty key or no `=` fails with `message`.
fn var_parser(
    message: String,
) -> impl Fn(&str) -> Result<(String, String), String> + Clone + Send + Sync + 'static {
    move |s: &str| match s.split_once('=') {
        Some((key, value)) if !key.is_empty() => Ok((key.to_owned(), value.to_owned())),
        _ => Err(message.clone()),
    }
}

/// A token Ctrl-C cancels. Set up before anything else, so that a Ctrl-C while the
/// workspace opens still cancels instead of killing the process.
fn cancel_on_ctrlc() -> CancellationToken {
    let cancel = CancellationToken::new();
    let on_ctrlc = cancel.clone();
    // Without a handler Ctrl-C still kills the process; nothing else to do on failure.
    let _ = ctrlc::set_handler(move || on_ctrlc.cancel());
    cancel
}

/// The engine of a `send` or `run` of `path` (script variable writes stay in memory),
/// and the passphrase to unlock secrets with once the workspace is open.
fn cli_engine(
    path: &Path,
    ca_cert_paths: Vec<String>,
) -> Result<(Engine, Option<String>), EngineError> {
    let (secret_store, unlock) = secret_options(path);
    let shared = EngineShared::new(SharedOptions {
        secret_store,
        settings_path: settings_path(),
        data_dir: None,
        script_writes_in_memory: true,
        network: Some(NetworkSettings {
            proxy_mode: ProxyMode::Env,
            ca_cert_paths,
            ..NetworkSettings::default()
        }),
        ..SharedOptions::default()
    })?;
    Ok((Engine::with_shared(shared), unlock))
}

fn send(t: &Translator, args: SendArgs) -> Result<(), Failure> {
    let cancel = cancel_on_ctrlc();
    let json = args.format == Format::Json;
    let (engine, unlock) = cli_engine(&args.file, args.cacert.clone())
        .map_err(|e| send_failed(json, None, Failure::Engine(e)))?;
    let id = engine
        .open_request_file(&args.file)
        .map_err(|e| send_failed(json, None, Failure::Engine(e)))?;
    let ctx = send_context(&engine, unlock, &args)
        .map_err(|f| send_failed(json, Some((&engine, id)), f))?;
    let kind = engine
        .request_kind_blocking(id)
        .map_err(|e| send_failed(json, Some((&engine, id)), Failure::Engine(e)))?;
    if matches!(kind, RequestKind::Grpc | RequestKind::Mcp) {
        return rpc::send(t, &engine, id, kind, ctx, cancel, json);
    }
    if json {
        let mut doc = engine
            .send_json_blocking(id, ctx, cancel)
            .map_err(|e| send_failed(json, Some((&engine, id)), Failure::Engine(e)))?;
        if let Err(f) = save_cookie_jar(&engine, args.cookie_jar.as_deref()) {
            let Some(d) = failure_diagnostic(&f) else {
                return Err(f);
            };
            report::set_send_error(&mut doc, &d);
        }
        let mut out = io::stdout().lock();
        writeln!(out, "{doc}")
            .and_then(|()| out.flush())
            .map_err(|e| Failure::Output(e.into()))?;
        return if doc["cancelled"] == true {
            Err(Failure::Cancelled)
        } else if !doc["error"].is_null() {
            Err(Failure::Reported)
        } else {
            Ok(())
        };
    }
    let response = match engine.execute_blocking(id, ctx, cancel) {
        Ok(ExecutionResult::Completed {
            response,
            warnings,
            tests,
            ..
        }) => {
            print_warnings(t, &warnings);
            print_tests(t, &tests);
            response
        }
        Ok(ExecutionResult::Cancelled) => return Err(Failure::Cancelled),
        Err(e) => return Err(Failure::Engine(e)),
    };
    save_cookie_jar(&engine, args.cookie_jar.as_deref())?;
    if args.timing {
        print_timing(t, &response.timing);
    }
    write_response(&response, args.include, &mut io::stdout().lock()).map_err(Failure::Output)
}

/// With `--format json`, prints `failure` (before anything was sent) as one
/// `sendrook.send/1` document for `request` (null when not known yet) and returns
/// [`Failure::Reported`]; otherwise, or when the document cannot be printed,
/// returns `failure` for `main` to print.
fn send_failed(json: bool, request: Option<(&Engine, Id)>, failure: Failure) -> Failure {
    let Some(d) = failure_diagnostic(&failure).filter(|_| json) else {
        return failure;
    };
    let doc = match request {
        Some((engine, id)) => engine.send_error_json_blocking(id, &d),
        None => report::send_error_json(None, &d),
    };
    let mut out = io::stdout().lock();
    match writeln!(out, "{doc}").and_then(|()| out.flush()) {
        Ok(()) => Failure::Reported,
        Err(_) => failure,
    }
}

/// `failure` as the `error` of a JSON document, with the English message; `None` for
/// failures that are not errors of the send.
fn failure_diagnostic(failure: &Failure) -> Option<Diagnostic> {
    match failure {
        Failure::Engine(e) => Some(report::diagnostic(e)),
        Failure::CookieJar(path, e) => {
            let args = BTreeMap::from([
                ("path".to_owned(), path.display().to_string()),
                ("message".to_owned(), e.to_string()),
            ]);
            let message = Translator::new("en").error(CLI_COOKIE_JAR, &args);
            Some(Diagnostic {
                code: CLI_COOKIE_JAR.to_owned(),
                args,
                message,
            })
        }
        _ => None,
    }
}

/// Unlocks secrets, imports the `--cookie-jar` file and builds the context of the send.
fn send_context(
    engine: &Engine,
    unlock: Option<String>,
    args: &SendArgs,
) -> Result<SendContext, Failure> {
    if let Some(passphrase) = unlock {
        engine
            .secret_unlock_blocking(passphrase)
            .map_err(Failure::Engine)?;
    }
    if let Some(jar) = &args.cookie_jar {
        match fs::read_to_string(jar) {
            Ok(json) => engine.cookies_import_json(json).map_err(Failure::Engine)?,
            // A jar file that does not exist yet is an empty jar.
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(Failure::CookieJar(jar.clone(), e)),
        }
    }
    let environment = match &args.env {
        Some(name) => engine
            .find_environment_blocking(name)
            .map(EnvironmentSelection::Id)
            .map_err(Failure::Engine)?,
        None => EnvironmentSelection::Active,
    };
    let env_file_vars = match &args.env_file {
        Some(path) => read_env_file(path).map_err(Failure::Engine)?,
        None => Variables::new(),
    };
    Ok(SendContext {
        environment,
        env_file_vars,
        // Later `--var` of the same key wins.
        overrides: args.vars.iter().cloned().collect(),
        prompt_answers: Variables::new(),
        strict: args.strict,
        untrusted_scripts: if args.trust {
            UntrustedScripts::Run
        } else {
            UntrustedScripts::Skip
        },
        data: Variables::new(),
        iteration: None,
    })
}

/// Saves the engine's cookies to the `--cookie-jar` file, if any.
fn save_cookie_jar(engine: &Engine, jar: Option<&Path>) -> Result<(), Failure> {
    if let Some(jar) = jar {
        let json = engine.cookies_export_json().map_err(Failure::Engine)?;
        write_private(jar, &json).map_err(|e| Failure::CookieJar(jar.to_path_buf(), e))?;
    }
    Ok(())
}

/// The secret store `SENDROOK_SECRET_STORE` and `SENDROOK_SECRETS_PASSPHRASE` pick for
/// the workspace holding `file` (see [`secret_store`]), and the passphrase that opens
/// the age file once the workspace is open: the store in `file` mode, the keychain
/// fallback in `os` mode.
fn secret_options(file: &Path) -> (Option<Arc<dyn SecretStore>>, Option<String>) {
    let mode = env::var("SENDROOK_SECRET_STORE").unwrap_or_default();
    let passphrase = env::var("SENDROOK_SECRETS_PASSPHRASE")
        .ok()
        .filter(|p| !p.is_empty());
    let store = secret_store(&mode, passphrase.as_deref(), file, keychain);
    (store, passphrase.filter(|_| mode != "none"))
}

/// Secret store of a send or import in `mode` (`SENDROOK_SECRET_STORE`); `None` = the engine
/// default (OS keychain, else the age file the passphrase unlocks). Without a
/// passphrase nothing can unlock the age file, so a missing keychain (`os()`
/// unavailable) reads as unavailable, never as locked.
fn secret_store(
    mode: &str,
    passphrase: Option<&str>,
    file: &Path,
    os: impl FnOnce() -> Arc<dyn SecretStore>,
) -> Option<Arc<dyn SecretStore>> {
    match (mode, passphrase) {
        ("none", _) | ("file", None) => Some(Arc::new(UnavailableStore)),
        ("file", Some(_)) => Some(Arc::new(FallbackStore::new(
            Arc::new(UnavailableStore),
            workspace_root(file).join(".sendrook").join("secrets.age"),
        ))),
        // `os` or unset: the keychain alone without a passphrase, else the
        // engine default (unlocked by the passphrase).
        (_, None) => Some(os()),
        _ => None,
    }
}

/// The OS keychain, or a store that is never available when there is none.
fn keychain() -> Arc<dyn SecretStore> {
    match KeyringStore::new() {
        Ok(k) => Arc::new(k),
        Err(_) => Arc::new(UnavailableStore),
    }
}

/// Writes `contents` to `path` readable by the owner only (0600 on unix): a temp
/// file beside it is written, then renamed over `path`.
fn write_private(path: &Path, contents: &str) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut tmp_name = OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(0o600))?;
    }
    f.write_all(contents.as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

/// Root of the workspace holding request `file`: the nearest directory upwards
/// with a manifest, else the file's directory.
fn workspace_root(file: &Path) -> PathBuf {
    let file = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let dir = file.parent().unwrap_or(Path::new("/"));
    dir.ancestors()
        .find(|d| d.join(MANIFEST).is_file())
        .unwrap_or(dir)
        .to_path_buf()
}

/// One translated line per warning on stderr (code + args, never values).
/// The report's warnings minus the preview's (which it repeats): what only the
/// commit found, e.g. an environment renamed or a plaintext credential. Each preview
/// warning cancels one equal report warning.
fn commit_added(preview: &[Diagnostic], report: &[Diagnostic]) -> Vec<Diagnostic> {
    let mut left: Vec<&Diagnostic> = preview.iter().collect();
    report
        .iter()
        .filter(|w| match left.iter().position(|p| p == w) {
            Some(i) => {
                left.swap_remove(i);
                false
            }
            None => true,
        })
        .cloned()
        .collect()
}

fn print_warnings(t: &Translator, warnings: &[Diagnostic]) {
    for d in warnings {
        eprintln!("[{}] {}", d.code, t.diagnostic(d));
    }
}

/// One stderr line per test: `cli-test-pass {name}` or `cli-test-fail {name, error}`.
fn print_tests(t: &Translator, tests: &[TestResult]) {
    for test in tests {
        eprintln!("{}", test_line(t, test));
    }
}

/// `cli-test-pass {name}` or `cli-test-fail {name, error}` of `test`.
fn test_line(t: &Translator, test: &TestResult) -> String {
    let mut args = BTreeMap::from([("name".to_owned(), test.name.clone())]);
    let id = if test.passed {
        "cli-test-pass"
    } else {
        args.insert("error".into(), test.error.clone().unwrap_or_default());
        "cli-test-fail"
    };
    t.message(id, &args)
}

/// Writes the response to `out`; a spilled body file is deleted afterwards, whether
/// writing succeeded or not.
fn write_response(response: &Response, include: bool, out: &mut dyn Write) -> anyhow::Result<()> {
    let _spill = match &response.body {
        ResponseBody::File(path) => Some(RemoveOnDrop(path)),
        ResponseBody::Memory(_) => None,
    };
    if include {
        match response.version {
            HttpVersion::Http11 => {
                writeln!(out, "HTTP/1.1 {} {}", response.status, response.reason)?
            }
            HttpVersion::Http2 => writeln!(out, "HTTP/2 {}", response.status)?,
        }
        for (name, value) in &response.headers {
            writeln!(out, "{name}: {value}")?;
        }
        writeln!(out)?;
    }
    match &response.body {
        ResponseBody::Memory(bytes) => out.write_all(bytes)?,
        ResponseBody::File(path) => {
            let mut body = File::open(path).with_context(|| path.display().to_string())?;
            io::copy(&mut body, out)?;
        }
    }
    out.flush()?;
    Ok(())
}

fn print_timing(t: &Translator, timing: &Timing) {
    let phases = [
        ("cli-timing-dns", timing.dns),
        ("cli-timing-connect", timing.connect),
        ("cli-timing-tls", timing.tls),
        ("cli-timing-ttfb", timing.ttfb),
        ("cli-timing-download", timing.download),
        ("cli-timing-total", timing.total),
    ];
    let labels: Vec<String> = phases
        .iter()
        .map(|(id, _)| t.message(id, &BTreeMap::new()))
        .collect();
    let width = labels.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    for (label, (_, us)) in labels.iter().zip(phases) {
        let ms = BTreeMap::from([("ms".to_owned(), format!("{:.2}", us as f64 / 1000.0))]);
        eprintln!("{label:<width$} {}", t.message("cli-timing-ms", &ms));
    }
}

/// Deletes the file when dropped; a file that is already gone is fine.
struct RemoveOnDrop<'a>(&'a Path);

impl Drop for RemoveOnDrop<'_> {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sendrook_model::Size;

    fn spilled(path: &Path) -> Response {
        Response {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            url: "http://127.0.0.1/".into(),
            headers: vec![("Content-Length".into(), "5".into())],
            body: ResponseBody::File(path.to_path_buf()),
            encoding: None,
            size: Size::default(),
            timing: Timing::default(),
            redirects: vec![],
            tls: None,
            wire_body: None,
        }
    }

    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("broken pipe"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn spilled_body_is_printed_then_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("body.bin");
        std::fs::write(&path, b"hello").unwrap();
        let mut out = Vec::new();
        write_response(&spilled(&path), false, &mut out).unwrap();
        assert_eq!(out, b"hello");
        assert!(!path.exists());
    }

    #[test]
    fn spilled_body_is_deleted_when_output_fails() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("body.bin");
        std::fs::write(&path, b"hello").unwrap();
        assert!(write_response(&spilled(&path), true, &mut Broken).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn ac03_os_mode_without_keychain_or_passphrase_reads_unavailable_not_locked() {
        let file = Path::new("req.yaml");
        for mode in ["os", ""] {
            let store = secret_store(mode, None, file, || Arc::new(UnavailableStore))
                .expect("a store without a passphrase");
            assert_eq!(
                store.get("k"),
                Err(sendrook_engine::SecretError::Unavailable),
                "mode {mode:?}"
            );
        }
        assert!(
            secret_store("os", Some("pw"), file, || unreachable!()).is_none(),
            "with a passphrase the engine default (keychain, else unlocked age file)"
        );
    }

    #[cfg(unix)]
    #[test]
    fn sec7_write_private_is_owner_only_even_over_a_world_readable_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("jar.json");
        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_private(&path, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1,
            "no temp left"
        );
    }
}
