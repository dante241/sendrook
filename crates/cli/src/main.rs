//! `sendrook` command-line client: a thin shell over `sendrook-engine`.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Parser, Subcommand};
use sendrook_engine::{CancellationToken, Engine, EngineError, ExecutionResult};
use sendrook_model::{HttpVersion, Response, ResponseBody, Timing};

#[derive(Parser)]
#[command(name = "sendrook", version, about = "Sendrook API client")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new workspace in <dir>.
    Init {
        dir: PathBuf,
        /// Workspace name (default: the directory name).
        #[arg(long)]
        name: Option<String>,
    },
    /// Send one `.req.yaml` request and print the response body.
    Send {
        file: PathBuf,
        /// Print the status line and headers before the body.
        #[arg(short = 'i', long)]
        include: bool,
        /// Print a timing breakdown to stderr.
        #[arg(long)]
        timing: bool,
    },
}

/// Why the command did not finish normally; mapped to an exit code in `main`.
enum Failure {
    Engine(EngineError),
    Output(anyhow::Error),
    Cancelled,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Init { dir, name } => init(&dir, name),
        Command::Send {
            file,
            include,
            timing,
        } => send(&file, include, timing),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Engine(e)) => {
            eprintln!("error[{}]: {e}", e.code());
            ExitCode::from(1)
        }
        Err(Failure::Output(e)) => {
            eprintln!("error[cli.io]: {e:#}");
            ExitCode::from(1)
        }
        Err(Failure::Cancelled) => {
            eprintln!("cancelled");
            ExitCode::from(130)
        }
    }
}

fn init(dir: &Path, name: Option<String>) -> Result<(), Failure> {
    let name = name.unwrap_or_else(|| default_name(dir));
    Engine::new()
        .and_then(|engine| engine.create_workspace_blocking(dir, &name))
        .map_err(Failure::Engine)?;
    Ok(())
}

/// Last component of the absolute `dir` (so `.` names the workspace after the cwd).
fn default_name(dir: &Path) -> String {
    std::path::absolute(dir)
        .ok()
        .and_then(|abs| abs.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "workspace".to_owned())
}

fn send(file: &Path, include: bool, timing: bool) -> Result<(), Failure> {
    let engine = Engine::new().map_err(Failure::Engine)?;
    let id = engine.open_request_file(file).map_err(Failure::Engine)?;
    let cancel = CancellationToken::new();
    let on_ctrlc = cancel.clone();
    // Without a handler Ctrl-C still kills the process; nothing else to do on failure.
    let _ = ctrlc::set_handler(move || on_ctrlc.cancel());
    let response = match engine.execute_blocking(id, cancel) {
        Ok(ExecutionResult::Completed { response, .. }) => response,
        Ok(ExecutionResult::Cancelled) => return Err(Failure::Cancelled),
        Err(e) => return Err(Failure::Engine(e)),
    };
    if timing {
        print_timing(&response.timing);
    }
    write_response(&response, include, &mut io::stdout().lock()).map_err(Failure::Output)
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

fn print_timing(t: &Timing) {
    for (label, us) in [
        ("dns", t.dns),
        ("connect", t.connect),
        ("tls", t.tls),
        ("ttfb", t.ttfb),
        ("download", t.download),
        ("total", t.total),
    ] {
        eprintln!("{label:<8} {:.2} ms", us as f64 / 1000.0);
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
}
