//! Token-based pretty printers (key order, duplicates and number text kept).

use crate::FormatError;

const INDENT: &str = "  ";

/// `text` indented by two spaces per level.
pub fn pretty_json(text: &str) -> Result<String, FormatError> {
    let s = text.as_bytes();
    let err = |i: usize| {
        let (line, column) = line_column(text, i);
        FormatError::JsonInvalid { line, column }
    };
    #[derive(PartialEq)]
    enum Expect {
        Value,
        Key,
        AfterValue,
    }
    let mut out = String::with_capacity(text.len() * 2);
    let mut stack: Vec<u8> = Vec::new();
    let mut expect = Expect::Value;
    let mut i = skip_ws(s, 0);
    loop {
        if expect == Expect::AfterValue && stack.is_empty() {
            break;
        }
        let Some(&c) = s.get(i) else {
            return Err(err(i));
        };
        match expect {
            Expect::Value => {
                match c {
                    b'{' | b'[' => {
                        let close = if c == b'{' { b'}' } else { b']' };
                        let next = skip_ws(s, i + 1);
                        if s.get(next) == Some(&close) {
                            out.push(char::from(c));
                            out.push(char::from(close));
                            i = next + 1;
                        } else {
                            out.push(char::from(c));
                            stack.push(c);
                            newline(&mut out, stack.len());
                            i = next;
                            expect = if c == b'{' {
                                Expect::Key
                            } else {
                                Expect::Value
                            };
                            continue;
                        }
                    }
                    b'"' => i = json_string(text, i, &mut out).ok_or_else(|| err(i))?,
                    b'-' | b'0'..=b'9' => {
                        let end = json_number(s, i).ok_or_else(|| err(i))?;
                        out.push_str(&text[i..end]);
                        i = end;
                    }
                    _ => {
                        let word = ["true", "false", "null"]
                            .into_iter()
                            .find(|w| s[i..].starts_with(w.as_bytes()))
                            .ok_or_else(|| err(i))?;
                        out.push_str(word);
                        i += word.len();
                    }
                }
                expect = Expect::AfterValue;
            }
            Expect::Key => {
                if c != b'"' {
                    return Err(err(i));
                }
                i = json_string(text, i, &mut out).ok_or_else(|| err(i))?;
                i = skip_ws(s, i);
                if s.get(i) != Some(&b':') {
                    return Err(err(i));
                }
                out.push_str(": ");
                i += 1;
                expect = Expect::Value;
            }
            Expect::AfterValue => {
                let top = stack.last().copied().unwrap_or_default();
                match c {
                    b',' => {
                        out.push(',');
                        newline(&mut out, stack.len());
                        i += 1;
                        expect = if top == b'{' {
                            Expect::Key
                        } else {
                            Expect::Value
                        };
                    }
                    b'}' | b']' if (top == b'{') == (c == b'}') => {
                        stack.pop();
                        newline(&mut out, stack.len());
                        out.push(char::from(c));
                        i += 1;
                    }
                    _ => return Err(err(i)),
                }
            }
        }
        i = skip_ws(s, i);
    }
    let end = skip_ws(s, i);
    if end != s.len() {
        return Err(err(end));
    }
    Ok(out)
}

/// `text` indented by two spaces per level; an element holding only text stays on one line.
pub fn pretty_xml(text: &str) -> Result<String, FormatError> {
    let err = |i: usize| {
        let (line, column) = line_column(text, i);
        FormatError::XmlInvalid { line, column }
    };
    let tokens = xml_tokens(text).map_err(err)?;
    let mut lines: Vec<String> = Vec::new();
    let mut open: Vec<&str> = Vec::new();
    let mut j = 0;
    while j < tokens.len() {
        let tok = &tokens[j];
        let indent = INDENT.repeat(open.len());
        match tok.kind {
            XmlKind::Start(name) => {
                let closes = |k: usize| matches!(tokens.get(k), Some(XmlToken { kind: XmlKind::End(n), .. }) if *n == name);
                if closes(j + 1) {
                    lines.push(format!("{indent}{}{}", tok.text, tokens[j + 1].text));
                    j += 2;
                    continue;
                }
                if matches!(
                    tokens.get(j + 1),
                    Some(XmlToken {
                        kind: XmlKind::Text,
                        ..
                    })
                ) && closes(j + 2)
                {
                    let inner = tokens[j + 1].text.trim();
                    lines.push(format!("{indent}{}{inner}{}", tok.text, tokens[j + 2].text));
                    j += 3;
                    continue;
                }
                lines.push(format!("{indent}{}", tok.text));
                open.push(name);
            }
            XmlKind::End(name) => {
                if open.pop() != Some(name) {
                    return Err(err(tok.pos));
                }
                lines.push(format!("{}{}", INDENT.repeat(open.len()), tok.text));
            }
            XmlKind::Text => lines.push(format!("{indent}{}", tok.text.trim())),
            XmlKind::Other => lines.push(format!("{indent}{}", tok.text)),
        }
        j += 1;
    }
    if !open.is_empty() {
        return Err(err(text.len()));
    }
    Ok(lines.join("\n"))
}

enum XmlKind<'a> {
    Start(&'a str),
    End(&'a str),
    /// Non-blank character data.
    Text,
    /// Self-closing element, comment, CDATA, declaration or processing instruction.
    Other,
}

struct XmlToken<'a> {
    kind: XmlKind<'a>,
    text: &'a str,
    pos: usize,
}

/// Tags and text of `text`; `Err` is the byte offset of a malformed construct.
fn xml_tokens(text: &str) -> Result<Vec<XmlToken<'_>>, usize> {
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        if !rest.starts_with('<') {
            let end = rest.find('<').map_or(text.len(), |n| i + n);
            if !text[i..end].trim().is_empty() {
                tokens.push(XmlToken {
                    kind: XmlKind::Text,
                    text: &text[i..end],
                    pos: i,
                });
            }
            i = end;
            continue;
        }
        let terminator = if rest.starts_with("<!--") {
            Some("-->")
        } else if rest.starts_with("<![CDATA[") {
            Some("]]>")
        } else if rest.starts_with("<?") {
            Some("?>")
        } else {
            None
        };
        let end = match terminator {
            Some(t) => rest.find(t).map(|n| i + n + t.len()),
            None => tag_end(rest).map(|n| i + n + 1),
        }
        .ok_or(i)?;
        let tag = &text[i..end];
        let kind = if terminator.is_some() || tag.starts_with("<!") || tag.ends_with("/>") {
            XmlKind::Other
        } else if let Some(name) = tag.strip_prefix("</") {
            XmlKind::End(tag_name(name))
        } else {
            XmlKind::Start(tag_name(&tag[1..]))
        };
        if matches!(kind, XmlKind::Start("") | XmlKind::End("")) {
            return Err(i);
        }
        tokens.push(XmlToken {
            kind,
            text: tag,
            pos: i,
        });
        i = end;
    }
    Ok(tokens)
}

/// Offset of the `>` closing the tag that starts `s`, skipping quoted attribute values.
fn tag_end(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if q == c => quote = None,
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn tag_name(s: &str) -> &str {
    let end = s
        .find(|c: char| c.is_whitespace() || c == '/' || c == '>')
        .unwrap_or(s.len());
    &s[..end]
}

fn newline(out: &mut String, depth: usize) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str(INDENT);
    }
}

fn skip_ws(s: &[u8], mut i: usize) -> usize {
    while s
        .get(i)
        .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
    {
        i += 1;
    }
    i
}

/// Copies the string literal at `start` verbatim; returns the offset after it.
fn json_string(text: &str, start: usize, out: &mut String) -> Option<usize> {
    let s = text.as_bytes();
    let mut i = start + 1;
    loop {
        match *s.get(i)? {
            b'"' => break,
            b'\\' => {
                i += match *s.get(i + 1)? {
                    b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => 2,
                    b'u' if s.get(i + 2..i + 6)?.iter().all(u8::is_ascii_hexdigit) => 6,
                    _ => return None,
                };
            }
            0..=0x1f => return None,
            _ => i += 1,
        }
    }
    out.push_str(&text[start..=i]);
    Some(i + 1)
}

/// End offset of the JSON number at `start`.
fn json_number(s: &[u8], start: usize) -> Option<usize> {
    let digits = |mut i: usize| {
        let from = i;
        while s.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        (i > from).then_some(i)
    };
    let mut i = start + usize::from(s.get(start) == Some(&b'-'));
    i = if s.get(i) == Some(&b'0') {
        i + 1
    } else {
        digits(i)?
    };
    if s.get(i) == Some(&b'.') {
        i = digits(i + 1)?;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        i += 1;
        if matches!(s.get(i), Some(b'+' | b'-')) {
            i += 1;
        }
        i = digits(i)?;
    }
    Some(i)
}

/// 1-based line and column (in characters) of byte offset `i`.
fn line_column(text: &str, i: usize) -> (u32, u32) {
    let before = text.get(..i).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column).unwrap_or(u32::MAX),
    )
}
