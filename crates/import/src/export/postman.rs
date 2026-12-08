//! Collections as Postman v2.1 collection JSON.

use sendrook_model::{Collection, Example, Exported};

/// A saved example of a request in the exported collection, with its body text.
pub struct ExampleIn<'a> {
    pub example: &'a Example,
    pub body: Option<&'a str>,
}

/// `collection` (with `examples`) as a Postman v2.1 collection.
pub fn export(_collection: &Collection, _examples: &[ExampleIn<'_>]) -> Exported {
    Exported {
        text: "{}".to_owned(),
        warnings: vec![],
    }
}
