//! Collections as HAR 1.2.

use sendrook_model::{Collection, Exported};

use super::postman::ExampleIn;

/// `collection` (with `examples`) as a HAR 1.2 log.
pub fn export(_collection: &Collection, _examples: &[ExampleIn<'_>]) -> Exported {
    Exported {
        text: String::new(),
        warnings: vec![],
    }
}
