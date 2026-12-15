//! Mock server logic without IO: route a request to a spec operation or a saved
//! example, and build the reply.

pub mod prefer;
pub mod respond;
pub mod route;
pub mod table;

pub use table::{MockTable, RouteMatch};

use sendrook_model::MockHitSource;

/// `code` of the problem body when no path matches.
pub const NO_ROUTE: &str = "mock.no_route";
/// `code` of the problem body when the path matches but the method does not.
pub const METHOD_NOT_ALLOWED: &str = "mock.method_not_allowed";
/// `code` of the problem body when no response of the operation fits.
pub const NO_RESPONSE: &str = "mock.no_response";
/// `code` of the problem body of an injected error.
pub const INJECTED_ERROR: &str = "mock.injected_error";

/// A request as the mock received it.
#[derive(Debug, Clone, PartialEq)]
pub struct MockRequest {
    pub method: String,
    /// Without the query, not percent-decoded.
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: Vec<(String, String)>,
}

/// A saved example the mock replays.
#[derive(Debug, Clone, PartialEq)]
pub struct MockExample {
    pub name: String,
    pub method: String,
    pub template: String,
    /// Literal query constraints.
    pub query: Vec<(String, String)>,
    /// Literal header constraints.
    pub headers: Vec<(String, String)>,
    pub operation: Option<String>,
    pub status: u16,
    pub response_headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What the mock answers.
#[derive(Debug, Clone, PartialEq)]
pub struct MockReply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub source: MockHitSource,
    pub operation: Option<String>,
    pub delay_ms: u32,
}
