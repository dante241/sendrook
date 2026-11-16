//! Request console: a bounded, redacted, in-memory log of sends shared by every engine
//! of the process; each change bumps the revision and is broadcast as [`ConsoleChanged`].

use sendrook_model::{ConsoleChanged, ConsoleEntry, ConsoleFilter, ConsoleSnapshot, Id};
use tokio::sync::broadcast;

use crate::{Engine, EngineError};

pub(crate) struct ConsoleStore {
    changes: broadcast::Sender<ConsoleChanged>,
}

impl Default for ConsoleStore {
    fn default() -> Self {
        ConsoleStore {
            changes: broadcast::channel(16).0,
        }
    }
}

impl Engine {
    /// Entries matching `filter`, newest first, with the current revision.
    pub fn console_list(&self, filter: ConsoleFilter) -> ConsoleSnapshot {
        let _ = filter;
        ConsoleSnapshot {
            revision: 0,
            entries: vec![],
            retained_bytes: 0,
            evicted_count: 0,
        }
    }

    pub fn console_get(&self, id: Id) -> Result<ConsoleEntry, EngineError> {
        let _ = id;
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Removes every entry; returns the new revision.
    pub fn console_clear(&self) -> u64 {
        0
    }

    /// The entries `ids` (in that order) as a JSON array.
    pub fn console_copy(&self, ids: Vec<Id>) -> Result<String, EngineError> {
        let _ = ids;
        Err(EngineError::Internal("not implemented".into()))
    }

    /// Every later console change.
    pub fn subscribe_console(&self) -> broadcast::Receiver<ConsoleChanged> {
        self.shared.console.changes.subscribe()
    }
}
