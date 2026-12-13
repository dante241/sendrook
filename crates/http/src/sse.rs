//! Server-Sent Events stream parser (pure, no IO), per WHATWG HTML §9.2.

const BOM: [u8; 3] = [0xEF, 0xBB, 0xBF];

/// Most bytes a line plus the data of the event it belongs to may buffer.
pub const MAX_EVENT_BYTES: usize = crate::ws::MAX_MESSAGE_BYTES;

/// One item of an event stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SseEvent {
    Event {
        event: String,
        data: String,
        id: Option<String>,
    },
    Comment(String),
    /// Reconnection time in milliseconds.
    Retry(u64),
    /// The buffered line and event data passed [`MAX_EVENT_BYTES`] (this many bytes);
    /// the parser takes nothing more.
    TooLarge(u64),
}

/// Incremental parser of a `text/event-stream` body.
#[derive(Debug, Default)]
pub struct Parser {
    last_event_id: Option<String>,
    /// Bytes of the line not yet ended by CR, LF or CRLF.
    line: Vec<u8>,
    /// The previous byte was a CR, so a following LF ends no further line.
    after_cr: bool,
    /// Leading bytes matched against the BOM so far.
    bom_matched: usize,
    /// The leading BOM check is over.
    started: bool,
    event_type: String,
    data: String,
    /// An event went over [`MAX_EVENT_BYTES`]: the stream is over.
    overflowed: bool,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// A parser for a reconnected stream: the last event id carries over until the
    /// stream sets another.
    pub fn resuming(last_event_id: Option<String>) -> Self {
        Self {
            last_event_id,
            ..Self::default()
        }
    }

    /// Feeds the next bytes of the stream; returns the items they complete.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<SseEvent> {
        let mut out = Vec::new();
        if self.overflowed {
            return out;
        }
        for &b in bytes {
            if !self.started {
                if b == BOM[self.bom_matched] {
                    self.bom_matched += 1;
                    self.started = self.bom_matched == BOM.len();
                    continue;
                }
                self.started = true;
                // A partial BOM match is ordinary line content.
                self.line.extend_from_slice(&BOM[..self.bom_matched]);
            }
            if std::mem::take(&mut self.after_cr) && b == b'\n' {
                continue;
            }
            match b {
                b'\r' | b'\n' => {
                    self.after_cr = b == b'\r';
                    let line = std::mem::take(&mut self.line);
                    self.process_line(&String::from_utf8_lossy(&line), &mut out);
                }
                _ => {
                    self.line.push(b);
                    let buffered = self.line.len() + self.data.len();
                    if buffered > MAX_EVENT_BYTES {
                        self.overflowed = true;
                        self.line = Vec::new();
                        self.data = String::new();
                        out.push(SseEvent::TooLarge(buffered as u64));
                        return out;
                    }
                }
            }
        }
        out
    }

    /// Ends the stream; returns what the buffered bytes still complete.
    /// An unterminated line or undispatched event is discarded.
    pub fn finish(self) -> Vec<SseEvent> {
        Vec::new()
    }

    fn process_line(&mut self, line: &str, out: &mut Vec<SseEvent>) {
        if line.is_empty() {
            self.dispatch(out);
            return;
        }
        if let Some(comment) = line.strip_prefix(':') {
            out.push(SseEvent::Comment(strip_space(comment).to_owned()));
            return;
        }
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, strip_space(value)),
            None => (line, ""),
        };
        match field {
            "event" => value.clone_into(&mut self.event_type),
            "data" => {
                self.data.push_str(value);
                self.data.push('\n');
            }
            "id" if !value.contains('\0') => {
                self.last_event_id = (!value.is_empty()).then(|| value.to_owned());
            }
            "retry" if !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit()) => {
                if let Ok(ms) = value.parse() {
                    out.push(SseEvent::Retry(ms));
                }
            }
            _ => {}
        }
    }

    fn dispatch(&mut self, out: &mut Vec<SseEvent>) {
        let event = std::mem::take(&mut self.event_type);
        let mut data = std::mem::take(&mut self.data);
        data.pop();
        if data.is_empty() {
            return;
        }
        out.push(SseEvent::Event {
            event: if event.is_empty() {
                "message".to_owned()
            } else {
                event
            },
            data,
            id: self.last_event_id.clone(),
        });
    }

    /// The last event id seen, for `Last-Event-ID` on reconnect.
    pub fn last_event_id(&self) -> Option<&str> {
        self.last_event_id.as_deref()
    }
}

/// Drops exactly one leading space of a field value.
fn strip_space(value: &str) -> &str {
    value.strip_prefix(' ').unwrap_or(value)
}

#[cfg(test)]
mod tests;
