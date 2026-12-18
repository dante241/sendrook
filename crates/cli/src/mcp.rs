//! `sendrook mcp`: the stdio bridge to the app's MCP server, or, when no app answers,
//! the read tools of one trusted workspace over stdio. Stdout carries JSON-RPC only;
//! every human-readable line goes to stderr.

use std::collections::BTreeMap;
use std::env;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use sendrook_engine::i18n::Translator;
use sendrook_engine::{Engine, EngineError};
use sendrook_mcp_server::{
    Activity, NoAsker, OneWorkspace, Toolbox, bridge_blocking, probe_blocking, read_token,
    serve_stdio_blocking,
};
use sendrook_platform::secrets::keychain;
use sendrook_platform::{SecretStore, UnavailableStore};

use crate::{CLI_IO, MANIFEST, block_on, cli_engine};

/// Exit code when the workspace cannot be served (not found, not trusted).
const EXIT_START: u8 = 2;

#[derive(clap::Args)]
pub struct McpArgs {
    path: Option<PathBuf>,
}

pub fn mcp(t: &Translator, args: McpArgs) -> ExitCode {
    let (engine, unlock) = match cli_engine(Vec::new()) {
        Ok(built) => built,
        Err(e) => return failed(t, &e, 1),
    };
    let settings = engine.user_settings().mcp_server;
    let port = settings.port;
    // The token leaves this process only when the app's server is on: with it off,
    // whatever holds the port is not Sendrook.
    let token = block_on(read_token(machine_store().as_ref()));
    let probed = token.and_then(|token| {
        if settings.enabled {
            probe_blocking(port, &token).map(|()| token)
        } else {
            Err(EngineError::McpServerAppUnreachable { port })
        }
    });
    let e = match probed {
        Ok(token) => {
            return match bridge_blocking(
                port,
                &token,
                io::BufReader::new(io::stdin()),
                io::stdout(),
            ) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => failed(t, &e, 1),
            };
        }
        Err(e) => e,
    };
    eprintln!("[{}] {}", e.code(), t.error(e.code(), &e.args()));
    let root = match args.path {
        Some(path) => std::path::absolute(&path).unwrap_or(path),
        None => cwd_root(),
    };
    let root_arg = BTreeMap::from([("root".to_owned(), root.display().to_string())]);
    eprintln!("{}", t.message("cli-mcp-fallback", &root_arg));
    if let Err(e) = open(&engine, &root, unlock) {
        return failed(t, &e, EXIT_START);
    }
    let workspaces = Arc::new(OneWorkspace::new(root, Arc::new(engine)));
    let tools = Arc::new(Toolbox::new(
        workspaces,
        Arc::new(NoAsker),
        Arc::new(Activity::new()),
    ));
    match serve_stdio_blocking(tools, io::BufReader::new(io::stdin()), io::stdout()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let args = BTreeMap::from([("message".to_owned(), e.to_string())]);
            eprintln!("error[{CLI_IO}]: {}", t.error(CLI_IO, &args));
            ExitCode::from(1)
        }
    }
}

/// The machine store holding the server's token: none with `SENDROOK_SECRET_STORE=none`,
/// the OS keychain otherwise.
fn machine_store() -> Arc<dyn SecretStore> {
    match env::var("SENDROOK_SECRET_STORE").as_deref() {
        Ok("none") => Arc::new(UnavailableStore),
        _ => keychain(),
    }
}

/// The nearest folder from the cwd up holding a workspace manifest, else the cwd.
fn cwd_root() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_default();
    cwd.ancestors()
        .find(|dir| dir.join(MANIFEST).is_file())
        .map_or_else(|| cwd.clone(), Path::to_path_buf)
}

/// Opens the workspace at `root` and requires it to be trusted.
fn open(engine: &Engine, root: &Path, unlock: Option<String>) -> Result<(), EngineError> {
    block_on(engine.open_workspace(root))?;
    if let Some(passphrase) = unlock {
        engine.secret_unlock_blocking(passphrase)?;
    }
    block_on(engine.trusted_gate())
}

fn failed(t: &Translator, e: &EngineError, code: u8) -> ExitCode {
    eprintln!("error[{}]: {}", e.code(), t.error(e.code(), &e.args()));
    ExitCode::from(code)
}
