//! Restorable deletes of the session.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};

use sendrook_model::UndoId;

use crate::ops::Removed;

/// Deletes kept restorable; older ones expire.
const CAPACITY: usize = 20;

/// Process-wide, so a handle from a previous session never matches a new delete.
static NEXT_ID: AtomicU32 = AtomicU32::new(0);

/// Recent deletes, newest last.
#[derive(Debug, Default)]
pub(crate) struct UndoStack(VecDeque<(UndoId, Vec<Removed>)>);

impl UndoStack {
    /// Records one delete (nodes in removal order); drops the oldest beyond capacity.
    pub(crate) fn push(&mut self, removed: Vec<Removed>) -> UndoId {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.0.push_back((id, removed));
        if self.0.len() > CAPACITY {
            self.0.pop_front();
        }
        id
    }

    pub(crate) fn get(&self, id: UndoId) -> Option<&[Removed]> {
        self.0
            .iter()
            .find(|(u, _)| *u == id)
            .map(|(_, r)| r.as_slice())
    }

    pub(crate) fn remove(&mut self, id: UndoId) {
        self.0.retain(|(u, _)| *u != id);
    }
}
