//! Server-Sent Events stream parser (pure, no IO).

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
}

/// Incremental parser of a `text/event-stream` body.
#[derive(Debug, Default)]
pub struct Parser {
    last_event_id: Option<String>,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds the next bytes of the stream; returns the items they complete.
    pub fn push(&mut self, _bytes: &[u8]) -> Vec<SseEvent> {
        Vec::new()
    }

    /// Ends the stream; returns what the buffered bytes still complete.
    pub fn finish(self) -> Vec<SseEvent> {
        Vec::new()
    }

    /// The last event id seen, for `Last-Event-ID` on reconnect.
    pub fn last_event_id(&self) -> Option<&str> {
        self.last_event_id.as_deref()
    }
}

#[cfg(test)]
mod tests;
