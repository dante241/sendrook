//! `sendrook` command-line client: a thin shell over `sendrook-engine`.

use std::collections::BTreeMap;
use std::env;
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use clap::{Arg, ArgAction, CommandFactory, FromArgMatches, Parser, Subcommand};
use sendrook_engine::i18n::Translator;
use sendrook_engine::{CancellationToken, Engine, EngineError, ExecutionResult};
use sendrook_model::{HttpVersion, Response, ResponseBody, SendContext, Timing};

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
    Send {
        file: PathBuf,
        #[arg(short = 'i', long)]
        include: bool,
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

/// Code printed when writing the response fails (not an engine error).
const CLI_IO: &str = "cli.io";

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().collect();
    let t = Translator::new(&language(&args));
    let matches = command(&t).get_matches_from(args);
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let result = match cli.command {
        Command::Init { dir, name } => init(&dir, name),
        Command::Send {
            file,
            include,
            timing,
        } => send(&t, &file, include, timing),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Engine(e)) => {
            eprintln!("error[{}]: {}", e.code(), t.error(e.code(), &e.args()));
            ExitCode::from(1)
        }
        Err(Failure::Output(e)) => {
            let args = BTreeMap::from([("message".to_owned(), format!("{e:#}"))]);
            eprintln!("error[{CLI_IO}]: {}", t.error(CLI_IO, &args));
            ExitCode::from(1)
        }
        Err(Failure::Cancelled) => {
            eprintln!("{}", t.message("cli-cancelled", &BTreeMap::new()));
            ExitCode::from(130)
        }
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
        })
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

fn send(t: &Translator, file: &Path, include: bool, timing: bool) -> Result<(), Failure> {
    let engine = Engine::new().map_err(Failure::Engine)?;
    let id = engine.open_request_file(file).map_err(Failure::Engine)?;
    let cancel = CancellationToken::new();
    let on_ctrlc = cancel.clone();
    // Without a handler Ctrl-C still kills the process; nothing else to do on failure.
    let _ = ctrlc::set_handler(move || on_ctrlc.cancel());
    let response = match engine.execute_blocking(id, SendContext::default(), cancel) {
        Ok(ExecutionResult::Completed { response, .. }) => response,
        Ok(ExecutionResult::Cancelled) => return Err(Failure::Cancelled),
        Err(e) => return Err(Failure::Engine(e)),
    };
    if timing {
        print_timing(t, &response.timing);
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
}
