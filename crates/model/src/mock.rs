//! Local mock servers: definitions, saved mocks, live info and traffic.

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Id};

/// Port a mock listens on when none is chosen.
pub const MOCK_DEFAULT_PORT: u16 = 4010;
/// Hits kept in the traffic log of one mock.
pub const MOCK_TRAFFIC_LIMIT: usize = 200;
/// Highest simulated latency.
pub const MOCK_LATENCY_MAX_MS: u32 = 60_000;
/// Larger saved example bodies are skipped.
pub const MOCK_EXAMPLE_LIMIT: u64 = 16 * 1024 * 1024;

/// Where a mock takes its routes and responses from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MockSource {
    /// A spec file, relative to the workspace root, under `specs/`.
    Spec { path: String },
    /// The saved examples of a collection.
    Collection { id: Id },
}

/// Simulated latency and error injection. Valid: `latency_ms` up to
/// [`MOCK_LATENCY_MAX_MS`], `error_rate` finite in `[0, 100]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MockKnobs {
    pub latency_ms: u32,
    /// Percentage of requests answered with an injected 500.
    pub error_rate: f64,
}

/// A mock to start. It always listens on `127.0.0.1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MockDef {
    pub id: Id,
    pub name: String,
    pub source: MockSource,
    /// `0` = any free port.
    pub port: u16,
    pub knobs: MockKnobs,
    pub seed: Option<u64>,
    /// Collection whose examples a spec source uses instead of its linked ones.
    pub collection: Option<Id>,
}

/// A mock saved in user settings, scoped to a workspace.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SavedMock {
    pub id: Id,
    pub workspace_id: Id,
    pub root: String,
    pub name: String,
    pub source: MockSource,
    pub port: u16,
    pub knobs: MockKnobs,
    pub seed: Option<u64>,
}

/// State of a mock; a saved mock not running has `running: false`, its saved port and
/// no operations or examples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MockInfo {
    pub id: Id,
    pub name: String,
    pub source: MockSource,
    pub port: u16,
    /// `http://127.0.0.1:<port>`.
    pub url: String,
    pub running: bool,
    pub knobs: MockKnobs,
    pub operations: u32,
    pub examples: u32,
    /// Why the last reload failed; the previous routes keep answering.
    pub error: Option<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
}

/// What answered a request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MockHitSource {
    /// A saved example.
    Example {
        name: String,
    },
    SpecExample,
    Generated,
    Injected,
    NoRoute,
    MethodNotAllowed,
    NoResponse,
    Preflight,
}

/// One request a mock answered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MockHit {
    pub mock: Id,
    pub seq: u64,
    /// Unix time in milliseconds.
    pub at_ms: u64,
    pub method: String,
    /// Path and query as received, sensitive query values masked.
    pub path: String,
    pub status: u16,
    pub ms: u32,
    pub source: MockHitSource,
    /// Operation key, e.g. `GET /users/{id}`.
    pub operation: Option<String>,
}

/// Live change of a mock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum MockEvent {
    Traffic { hit: MockHit },
    Changed { info: MockInfo },
}
