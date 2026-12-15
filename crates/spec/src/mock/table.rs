//! The routing table of a mock: spec operations and saved examples.

use sendrook_model::MockKnobs;
use serde_json::Value;

use super::{MockExample, MockReply, MockRequest, respond};

/// What a request matched.
#[derive(Debug)]
pub enum RouteMatch<'a> {
    /// A spec operation; `op` and `path_item` point into [`MockTable::doc`].
    Operation {
        key: String,
        op: &'a Value,
        path_item: &'a Value,
    },
    Example {
        name: &'a str,
        example: &'a MockExample,
    },
    MethodNotAllowed {
        allow: Vec<String>,
    },
    NoRoute {
        detail: String,
    },
}

/// Routes of a spec and saved examples.
#[derive(Debug)]
pub struct MockTable {
    doc: Option<Value>,
    examples: Vec<MockExample>,
}

impl MockTable {
    pub fn build(spec: Option<&Value>, examples: Vec<MockExample>) -> MockTable {
        MockTable {
            doc: spec.cloned(),
            examples,
        }
    }

    /// Operations of the spec.
    pub fn operations(&self) -> u32 {
        0
    }

    /// Saved examples.
    pub fn examples(&self) -> u32 {
        0
    }

    /// The spec root.
    pub fn doc(&self) -> Option<&Value> {
        self.doc.as_ref()
    }

    /// Saved examples of operation `key`, in list order, constraints ignored.
    pub fn examples_for<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a MockExample> + 'a {
        self.examples
            .iter()
            .filter(move |e| e.operation.as_deref() == Some(key))
    }

    pub fn route(&self, _req: &MockRequest) -> RouteMatch<'_> {
        RouteMatch::NoRoute {
            detail: String::new(),
        }
    }

    pub fn respond(&self, req: &MockRequest, knobs: &MockKnobs, draw: f64) -> MockReply {
        respond::matched(self, &self.route(req), req, knobs, draw)
    }
}

#[cfg(test)]
mod tests;
