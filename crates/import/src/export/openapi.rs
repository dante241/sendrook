//! Collections as OpenAPI 3.0.3.

use sendrook_model::{Collection, Exported};

use super::postman::ExampleIn;

/// `collection` (with `examples`) as an OpenAPI 3.0.3 document.
pub fn export(_collection: &Collection, _examples: &[ExampleIn<'_>]) -> Exported {
    Exported {
        text: String::new(),
        warnings: vec![],
    }
}
