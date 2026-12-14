//! Transport over the stdin/stdout of a local command.

use sendrook_model::McpEra;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout};
use tokio::sync::mpsc;

use crate::error::McpError;
use crate::transport::{Incoming, Transport};

/// Longest stderr line kept; the rest is cut.
const STDERR_MAX: usize = 4 * 1024;

/// One JSON-RPC message per line on stdin/stdout; stderr lines become
/// [`Incoming::Stderr`]. The process itself stays with the caller.
#[derive(Debug)]
pub struct StdioTransport {
    stdin: Option<ChildStdin>,
}

impl StdioTransport {
    pub fn new(
        stdin: ChildStdin,
        stdout: ChildStdout,
        stderr: ChildStderr,
    ) -> (StdioTransport, mpsc::Receiver<Incoming>) {
        let (tx, rx) = mpsc::channel(256);
        let out = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.trim().is_empty() {
                    continue;
                }
                // stdout carries only JSON-RPC; anything else is a diagnostic.
                let incoming = match serde_json::from_str(&line) {
                    Ok(value) => Incoming::Message { value, raw: line },
                    Err(_) => Incoming::Stderr(cut(line)),
                };
                if out.send(incoming).await.is_err() {
                    return;
                }
            }
            let _ = out.send(Incoming::Closed { code: None }).await;
        });
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if tx.send(Incoming::Stderr(cut(line))).await.is_err() {
                    return;
                }
            }
        });
        (StdioTransport { stdin: Some(stdin) }, rx)
    }
}

fn cut(mut line: String) -> String {
    if line.len() > STDERR_MAX {
        let mut end = STDERR_MAX;
        while !line.is_char_boundary(end) {
            end -= 1;
        }
        line.truncate(end);
    }
    line
}

impl Transport for StdioTransport {
    async fn send(&mut self, msg: serde_json::Value) -> Result<(), McpError> {
        let gone = || McpError::ServerExited {
            code: None,
            stderr: String::new(),
        };
        let stdin = self.stdin.as_mut().ok_or_else(gone)?;
        let mut line = msg.to_string();
        line.push('\n');
        stdin.write_all(line.as_bytes()).await.map_err(|_| gone())?;
        stdin.flush().await.map_err(|_| gone())
    }

    fn set_protocol(&mut self, _era: McpEra, _version: &str) {}

    /// Closes stdin, which asks a stdio server to exit.
    async fn close(&mut self) {
        self.stdin = None;
    }
}

/// Splits a command line into words the POSIX way (`'…'`, `"…"`, `\`), without
/// any expansion; an empty line gives no words.
pub fn split_command(line: &str) -> Result<Vec<String>, McpError> {
    let invalid = |reason: &str| McpError::SpawnFailed {
        program: line.to_owned(),
        reason: reason.to_owned(),
    };
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if let Some(done) = word.take() {
                    words.push(done);
                }
            }
            '\'' => {
                let current = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(c) => current.push(c),
                        None => return Err(invalid("unterminated single quote")),
                    }
                }
            }
            '"' => {
                let current = word.get_or_insert_with(String::new);
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => match chars.next() {
                            Some(c @ ('"' | '\\' | '$' | '`')) => current.push(c),
                            Some('\n') => {}
                            Some(c) => {
                                current.push('\\');
                                current.push(c);
                            }
                            None => return Err(invalid("unterminated double quote")),
                        },
                        Some(c) => current.push(c),
                        None => return Err(invalid("unterminated double quote")),
                    }
                }
            }
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(c) => word.get_or_insert_with(String::new).push(c),
                None => return Err(invalid("trailing backslash")),
            },
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    Ok(words)
}

#[cfg(test)]
#[path = "stdio/tests.rs"]
mod tests;
