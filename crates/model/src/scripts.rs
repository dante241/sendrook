//! Pre-request and post-response scripts, the test results they produce, and workspace trust.

use serde::de::{self, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{Diagnostic, Id};

/// Scripts of a collection, folder or request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Scripts {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pre_request: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub post_response: String,
    /// Postman events of a kind Sendrook does not run, kept verbatim.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub postman_events: Vec<Value>,
}

impl Scripts {
    pub fn is_empty(&self) -> bool {
        self.pre_request.is_empty()
            && self.post_response.is_empty()
            && self.postman_events.is_empty()
    }

    /// Non-empty pre-request and post-response blocks: the blocks a send runs.
    pub fn block_count(&self) -> u32 {
        u32::from(!self.pre_request.is_empty()) + u32::from(!self.post_response.is_empty())
    }

    /// Reads a Postman `event` array: `prerequest` and `test` events become the two blocks
    /// (events of one kind joined by `\n`), every other event is returned as kept.
    /// `None` when `value` is not an array of event objects.
    pub fn from_postman_events(value: &Value) -> Option<(Scripts, Vec<Value>)> {
        let events = value.as_array()?;
        let mut scripts = Scripts::default();
        let mut kept = Vec::new();
        for event in events {
            let event = event.as_object()?;
            let block = match event.get("listen").and_then(Value::as_str) {
                Some("prerequest") => &mut scripts.pre_request,
                Some("test") => &mut scripts.post_response,
                _ => {
                    kept.push(Value::Object(event.clone()));
                    continue;
                }
            };
            let code = match event.get("script").and_then(|s| s.get("exec")) {
                Some(Value::String(code)) => code.clone(),
                Some(Value::Array(lines)) => lines
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => continue,
            };
            if !block.is_empty() {
                block.push('\n');
            }
            block.push_str(&code);
        }
        Some((scripts, kept))
    }

    /// Postman `event` array of the non-empty blocks (pre-request first), one `exec` line per
    /// script line.
    pub fn to_postman_events(&self) -> Vec<Value> {
        [
            ("prerequest", &self.pre_request),
            ("test", &self.post_response),
        ]
        .into_iter()
        .filter(|(_, code)| !code.is_empty())
        .map(|(listen, code)| {
            json!({
                "listen": listen,
                "script": {"type": "text/javascript", "exec": code.split('\n').collect::<Vec<_>>()},
            })
        })
        .collect()
    }
}

/// The typed map form of [`Scripts`].
#[derive(Deserialize)]
struct TypedScripts {
    #[serde(default)]
    pre_request: String,
    #[serde(default)]
    post_response: String,
    #[serde(default)]
    postman_events: Vec<Value>,
}

/// Reads the typed map or a Postman event array (as files and history of older versions
/// stored it); anything else is an error.
impl<'de> Deserialize<'de> for Scripts {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        match value {
            Value::Object(_) => {
                let typed: TypedScripts =
                    serde_json::from_value(value).map_err(de::Error::custom)?;
                Ok(Scripts {
                    pre_request: typed.pre_request,
                    post_response: typed.post_response,
                    postman_events: typed.postman_events,
                })
            }
            Value::Array(_) => {
                let (mut scripts, kept) =
                    Scripts::from_postman_events(&value).ok_or_else(|| {
                        de::Error::custom("scripts: every Postman event must be an object")
                    })?;
                scripts.postman_events = kept;
                Ok(scripts)
            }
            _ => Err(de::Error::custom(
                "scripts: expected a map or a list of Postman events",
            )),
        }
    }
}

/// Where a test result came from: `pm.test` in a script or an assertion row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TestSource {
    Script,
    Assertion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TestResult {
    pub name: String,
    pub passed: bool,
    pub error: Option<String>,
    pub source: TestSource,
    /// Location of the script that ran the test.
    pub owner: String,
    pub elapsed_us: u64,
    /// Why a failed assertion failed, for the UI to translate; `error` keeps the English text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Diagnostic>,
}

/// A workspace root the user chose to trust on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TrustedWorkspace {
    pub id: Id,
    pub root: String,
    pub trusted_unix_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TrustState {
    Trusted,
    Unknown,
    Denied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TrustDecision {
    Trust,
    Deny,
    Revoke,
}

/// How the workspace arrived: a git checkout or a plain folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum TrustOrigin {
    Git,
    Folder,
}

/// Count of non-empty script blocks in a workspace, by where they live.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScriptCensus {
    pub total: u32,
    pub collection: bool,
    pub folders: u32,
    pub requests: u32,
    /// Local MCP commands (stdio transports) the workspace would start.
    #[serde(default)]
    pub commands: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct WorkspaceTrust {
    pub state: TrustState,
    pub census: ScriptCensus,
    pub origin: TrustOrigin,
}

/// What a send does with scripts of a workspace that is not trusted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum UntrustedScripts {
    /// Fail with `workspace.trust_required` so the caller can ask.
    Ask,
    #[default]
    Skip,
    Run,
}
