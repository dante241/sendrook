//! Transport over the stdin/stdout of a local command.

use sendrook_model::McpEra;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout};
use tokio::sync::mpsc;

use crate::error::McpError;
use crate::transport::{Incoming, MAX_MESSAGE_BYTES, Transport};

/// Longest stderr line kept; the rest is cut.
const STDERR_MAX: usize = 4 * 1024;

/// One JSON-RPC message per line on stdin/stdout; stderr lines become
/// [`Incoming::Stderr`]. The process itself stays with the caller.
#[derive(Debug)]
pub struct StdioTransport {
    stdin: Option<ChildStdin>,
}

impl StdioTransport {
    /// The transport over a started server's pipes, and the receiver of what it
    /// sends; a stdout line above [`MAX_MESSAGE_BYTES`] fails every pending request.
    pub fn new(
        stdin: ChildStdin,
        stdout: ChildStdout,
        stderr: ChildStderr,
    ) -> (StdioTransport, mpsc::Receiver<Incoming>) {
        let (tx, rx) = mpsc::channel(256);
        let out = tx.clone();
        tokio::spawn(async move {
            let mut stdout = BufReader::new(stdout);
            let max = usize::try_from(MAX_MESSAGE_BYTES).unwrap_or(usize::MAX);
            while let Some((line, bytes)) = read_line(&mut stdout, max).await {
                let incoming = if bytes > MAX_MESSAGE_BYTES {
                    let error = McpError::MessageTooLarge {
                        bytes,
                        max: MAX_MESSAGE_BYTES,
                    };
                    Incoming::Failed { id: None, error }
                } else {
                    let line = String::from_utf8_lossy(&line).into_owned();
                    if line.trim().is_empty() {
                        continue;
                    }
                    // stdout carries only JSON-RPC; anything else is a diagnostic.
                    match serde_json::from_str(&line) {
                        Ok(value) => Incoming::Message { value, raw: line },
                        Err(_) => Incoming::Stderr(cut(line)),
                    }
                };
                if out.send(incoming).await.is_err() {
                    return;
                }
            }
            let _ = out.send(Incoming::Closed { code: None }).await;
        });
        tokio::spawn(async move {
            let mut stderr = BufReader::new(stderr);
            while let Some((line, _)) = read_line(&mut stderr, STDERR_MAX).await {
                let line = cut(String::from_utf8_lossy(&line).into_owned());
                if tx.send(Incoming::Stderr(line)).await.is_err() {
                    return;
                }
            }
        });
        (StdioTransport { stdin: Some(stdin) }, rx)
    }
}

/// The next line of `reader` without its end: its first `keep` bytes and its full
/// length (the rest is read and dropped); `None` at the end or on a read error.
pub(crate) async fn read_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    keep: usize,
) -> Option<(Vec<u8>, u64)> {
    let mut line = Vec::new();
    let mut bytes = 0u64;
    let mut any = false;
    loop {
        let available = reader.fill_buf().await.ok()?;
        if available.is_empty() {
            return any.then_some((line, bytes));
        }
        any = true;
        let end = available.iter().position(|b| *b == b'\n');
        let part = &available[..end.unwrap_or(available.len())];
        let room = keep.saturating_sub(line.len());
        line.extend_from_slice(&part[..part.len().min(room)]);
        bytes += part.len() as u64;
        let used = end.map_or(available.len(), |i| i + 1);
        reader.consume(used);
        if end.is_some() {
            if line.last() == Some(&b'\r') {
                line.pop();
                bytes -= 1;
            }
            return Some((line, bytes));
        }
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
/// any expansion; an empty line gives no words. A `{{…}}` template stays whole inside
/// its word, whatever it holds, so a line can be split before it is interpolated.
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
            '{' if chars.as_str().starts_with('{') => {
                let current = word.get_or_insert_with(String::new);
                current.push('{');
                let rest = chars.as_str();
                let end = rest.find("}}").map_or(rest.len(), |i| i + 2);
                current.push_str(&rest[..end]);
                chars = rest[end..].chars();
            }
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    Ok(words)
}

#[cfg(test)]
#[path = "stdio/tests.rs"]
mod tests;
