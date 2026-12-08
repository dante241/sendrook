//! Requests as JavaScript fetch code.

use sendrook_model::{ResolvedRequest, Snippet};

pub(crate) fn render(_req: &ResolvedRequest) -> Snippet {
    Snippet {
        text: String::new(),
        warnings: vec![],
    }
}
