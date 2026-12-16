//! The history entry of a session: one per session that opened, written when it closes,
//! its body the message log as JSONL.

use sendrook_model::{Diagnostic, HttpVersion, SentRequest, SessionMessage, Size, Timing};
use tokio::runtime::Handle;

use crate::console_redact::Secrets;
use crate::history::{Ended, Seen, Sending};
use crate::history_mask::mask_json;
use sendrook_model::protocol_api::shown;

/// The handshake head the entry shows.
pub(crate) struct Head {
    pub(crate) sent: SentRequest,
    pub(crate) status: u16,
    pub(crate) reason: String,
    pub(crate) version: HttpVersion,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) timing: Timing,
    pub(crate) warnings: Vec<Diagnostic>,
}

/// The entry of an open session, its JSONL body growing with each message.
pub(crate) struct Entry {
    sending: Sending,
    seen: Seen,
    head: Head,
    /// The leading JSONL bytes kept.
    body: Vec<u8>,
    /// Every JSONL byte, kept or not.
    len: u64,
    /// Bytes kept: the limit plus room for a secret cut by it.
    keep: usize,
    /// Longest `text` of a line.
    max: usize,
    /// Secret values inserted after the entry was made (an MCP call's arguments),
    /// masked in every line pushed once they are known.
    learned: Secrets,
}

impl Entry {
    pub(crate) fn new(sending: Sending, seen: Seen, keep: u64, head: Head) -> Self {
        let max = usize::try_from(sending.limits.max_body_bytes).unwrap_or(usize::MAX);
        Entry {
            sending,
            seen,
            head,
            body: Vec::new(),
            len: 0,
            keep: usize::try_from(keep).unwrap_or(usize::MAX),
            max,
            learned: Secrets::default(),
        }
    }

    /// Masks `values`, inserted after the entry was made, in every line pushed from now.
    pub(crate) fn learn(&mut self, values: &[String]) {
        for value in values {
            self.learned.add_value(value);
        }
    }

    /// Appends the line of `m` (raw bytes `data`): JSON text masked, binary as base64;
    /// a dialect's `event`, `ack_id`, `op_id`, and MQTT's `topic`, `qos`, `retain` and
    /// `packet_id` when the message has them.
    pub(crate) fn push(&mut self, m: &SessionMessage, binary: bool, data: &[u8]) {
        let mut text = shown(binary, data, self.max).0;
        if !binary && let Some(masked) = mask_json(text.as_bytes(), false) {
            text = String::from_utf8_lossy(&masked).into_owned();
        }
        self.learned.scrub_in_place(&mut text);
        let mut tags = String::new();
        if let Some(event) = &m.event {
            tags += &format!(
                ",\"event\":{}",
                serde_json::to_string(event).unwrap_or_default()
            );
        }
        if let Some(ack_id) = m.ack_id {
            tags += &format!(",\"ack_id\":{ack_id}");
        }
        if let Some(op_id) = &m.op_id {
            tags += &format!(
                ",\"op_id\":{}",
                serde_json::to_string(op_id).unwrap_or_default()
            );
        }
        if let Some(topic) = &m.topic {
            tags += &format!(
                ",\"topic\":{}",
                serde_json::to_string(topic).unwrap_or_default()
            );
        }
        if let Some(qos) = m.qos {
            tags += &format!(",\"qos\":{qos}");
        }
        if let Some(retain) = m.retain {
            tags += &format!(",\"retain\":{retain}");
        }
        if let Some(packet_id) = m.packet_id {
            tags += &format!(",\"packet_id\":{packet_id}");
        }
        let line = format!(
            "{{\"seq\":{},\"dir\":{},\"at\":{},\"kind\":{},\"size\":{}{tags},\"text\":{}}}",
            m.seq,
            serde_json::to_string(&m.dir).unwrap_or_default(),
            m.at_unix_us,
            serde_json::to_string(&m.kind).unwrap_or_default(),
            m.size,
            serde_json::to_string(&text).unwrap_or_default(),
        );
        self.push_line(&line);
    }

    /// Appends one line of the driver's own (e.g. a final status), newline added.
    pub(crate) fn push_line(&mut self, line: &str) {
        let line = format!("{line}\n");
        self.len += line.len() as u64;
        let room = self.keep.saturating_sub(self.body.len());
        self.body
            .extend_from_slice(&line.as_bytes()[..line.len().min(room)]);
    }

    /// Writes the entry in the background.
    pub(crate) fn record(self, handle: &Handle) {
        let Entry {
            sending,
            seen,
            head,
            body,
            len,
            ..
        } = self;
        let ended = Ended::Completed {
            sent: head.sent,
            status: head.status,
            reason: head.reason,
            version: head.version,
            headers: head.headers,
            size: Size {
                headers: 0,
                wire: len,
                body: len,
            },
            timing: head.timing,
            body,
            tests: Vec::new(),
            script_logs: Vec::new(),
        };
        sending.record(handle, seen, head.warnings, ended);
    }
}
