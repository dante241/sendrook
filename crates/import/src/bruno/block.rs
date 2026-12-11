//! The `.bru` block syntax: top-level `name {…}` / `name […]` blocks whose body
//! is indented by two spaces and whose closer sits alone at column 0.

use crate::ImportError;

/// One top-level block with its body lines as written.
#[derive(Debug, Clone)]
pub(crate) struct Block {
    pub name: String,
    /// 1-based line of the opening `name {`.
    pub line: u32,
    lines: Vec<String>,
}

/// One `key: value` row of a dictionary block; `~key` is disabled.
#[derive(Debug, Clone)]
pub(crate) struct Row {
    pub key: String,
    pub value: String,
    pub enabled: bool,
    /// From a preceding `@description(…)` annotation.
    pub description: Option<String>,
    /// From a trailing `@contentType(…)` annotation.
    pub content_type: Option<String>,
}

/// The blocks of `text`; `file` names the source in syntax errors.
pub(crate) fn parse(bytes: &[u8], file: &str) -> Result<Vec<Block>, ImportError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let line = bytes[..e.valid_up_to()]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        syntax(file, line_no(line))
    })?;
    let mut blocks = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        let header = line.trim_end();
        if header.trim_start().is_empty() {
            continue;
        }
        let line = line_no(i);
        let (name, closer) = open(header).ok_or_else(|| syntax(file, line))?;
        let mut block = Block {
            name: name.to_owned(),
            line,
            lines: Vec::new(),
        };
        if header.ends_with("{}") || header.ends_with("[]") {
            blocks.push(block);
            continue;
        }
        loop {
            match lines.next() {
                None => return Err(syntax(file, line)),
                Some((_, body)) if body.trim_end() == closer => break,
                Some((_, body)) => block.lines.push(body.to_owned()),
            }
        }
        blocks.push(block);
    }
    Ok(blocks)
}

/// `(name, closer)` of a block header line `name {` / `name [`.
fn open(header: &str) -> Option<(&str, &str)> {
    let (rest, closer) = if let Some(rest) = header.strip_suffix('{') {
        (rest, "}")
    } else if let Some(rest) = header.strip_suffix("{}") {
        (rest, "}")
    } else if let Some(rest) = header.strip_suffix('[') {
        (rest, "]")
    } else {
        (header.strip_suffix("[]")?, "]")
    };
    let name = rest.trim();
    let valid = !name.is_empty() && !name.contains(char::is_whitespace) && !header.starts_with(' ');
    valid.then_some((name, closer))
}

fn line_no(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

pub(crate) fn syntax(file: &str, line: u32) -> ImportError {
    ImportError::Bru {
        file: file.to_owned(),
        line,
    }
}

impl Block {
    /// The body with exactly two leading spaces dropped from each line.
    pub fn text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.strip_prefix("  ").unwrap_or(l.trim_start()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Items of a list block (`vars:secret [a, b]`): `(name, enabled)`.
    pub fn items(&self) -> Vec<(String, bool)> {
        self.lines
            .iter()
            .map(|l| l.trim().trim_end_matches(',').trim())
            .filter(|l| !l.is_empty())
            .map(|l| match l.strip_prefix('~') {
                Some(name) => (name.to_owned(), false),
                None => (l.to_owned(), true),
            })
            .collect()
    }

    /// Rows of a dictionary block, with `'''` multi-line values and annotations.
    pub fn rows(&self, file: &str) -> Result<Vec<Row>, ImportError> {
        let mut rows = Vec::new();
        let mut description = None;
        let mut lines = self.lines.iter().enumerate();
        let line_of = |i: usize| self.line.saturating_add(line_no(i));
        while let Some((i, line)) = lines.next() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(annotation) = line.strip_prefix('@') {
                let mut text = annotation.to_owned();
                if annotation.ends_with("('''") {
                    let mut body = Vec::new();
                    loop {
                        let (_, next) = lines.next().ok_or_else(|| syntax(file, line_of(i)))?;
                        if next.trim().starts_with("'''") {
                            break;
                        }
                        body.push(outdent(next, 4));
                    }
                    text = format!("description('''{}''')", body.join("\n"));
                }
                if let Some(value) = text
                    .strip_prefix("description(")
                    .and_then(|v| v.strip_suffix(')'))
                {
                    let value = value.trim_start_matches("'''").trim_end_matches("'''");
                    description = Some(value.to_owned());
                }
                continue;
            }
            let (key, value) = line
                .split_once(':')
                .ok_or_else(|| syntax(file, line_of(i)))?;
            let (key, enabled) = match key.trim().strip_prefix('~') {
                Some(key) => (key, false),
                None => (key.trim(), true),
            };
            let mut value = value.trim().to_owned();
            if value.starts_with("'''") && !value[3..].contains("'''") {
                let mut body = Vec::new();
                loop {
                    let (_, next) = lines.next().ok_or_else(|| syntax(file, line_of(i)))?;
                    if let Some(rest) = next.trim().strip_prefix("'''") {
                        value = format!("{}{rest}", body.join("\n"));
                        break;
                    }
                    body.push(outdent(next, 4));
                }
            }
            let (value, content_type) = content_type(&value);
            rows.push(Row {
                key: key.to_owned(),
                value,
                enabled,
                description: description.take(),
                content_type,
            });
        }
        Ok(rows)
    }
}

/// `line` without up to `n` leading spaces.
fn outdent(line: &str, n: usize) -> &str {
    let spaces = line.len() - line.trim_start_matches(' ').len();
    &line[spaces.min(n)..]
}

/// `value` split from a trailing ` @contentType(…)`.
fn content_type(value: &str) -> (String, Option<String>) {
    if let Some((head, tail)) = value.rsplit_once("@contentType(")
        && let Some(kind) = tail.strip_suffix(')')
    {
        return (head.trim_end().to_owned(), Some(kind.to_owned()));
    }
    (value.to_owned(), None)
}
