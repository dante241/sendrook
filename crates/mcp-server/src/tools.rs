//! The tools offered to AI apps and the ports they need from the composition root.

mod read;
mod send;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use sendrook_engine::{CancellationToken, Engine, EngineError};
use sendrook_mcp::server::{BoxFuture, CallCx, CallError, ToolDef, ToolResult, Tools};
use sendrook_model::{Environment, McpActivity, McpOutcome, RequestKind};
use serde_json::{Value, json};

use crate::service::Activity;

/// The workspaces the tools may reach.
pub trait Workspaces: Send + Sync {
    /// Roots of the trusted workspaces.
    fn trusted(&self) -> Vec<PathBuf>;
    /// The engine of the workspace at `root`.
    fn open(&self, root: &Path) -> BoxFuture<'_, Result<Arc<Engine>, EngineError>>;
}

/// What the user is asked before a send.
#[derive(Debug, Clone, PartialEq)]
pub struct PermissionAsk {
    pub client: String,
    pub workspace: PathBuf,
    pub request_name: String,
    pub method: Option<String>,
    pub kind: RequestKind,
    pub environment: Option<String>,
    pub snippet: String,
    pub unsaved: bool,
    /// The window of the app the call came from; `None` for an outside client.
    pub origin: Option<String>,
}

/// The user's answer; `Timeout` carries the asker's own limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    Timeout { seconds: u64 },
    Unavailable,
    Busy,
}

/// Asks the user whether a send may go out.
pub trait PermissionAsker: Send + Sync {
    fn ask(&self, ask: PermissionAsk, cancel: CancellationToken) -> BoxFuture<'_, Decision>;
}

/// The tools `list_workspaces`, `list_collections`, `get_request` and `send_request`.
pub struct Toolbox {
    workspaces: Arc<dyn Workspaces>,
    asker: Arc<dyn PermissionAsker>,
    activity: Arc<Activity>,
    defs: Vec<ToolDef>,
}

impl Toolbox {
    pub fn new(
        workspaces: Arc<dyn Workspaces>,
        asker: Arc<dyn PermissionAsker>,
        activity: Arc<Activity>,
    ) -> Self {
        Self {
            workspaces,
            asker,
            activity,
            defs: defs(),
        }
    }

    /// The engine of `workspace` when it is one of the trusted roots and its trust
    /// state is `Trusted` now.
    async fn engine_of(&self, workspace: &str) -> Result<Arc<Engine>, EngineError> {
        let root = Path::new(workspace);
        if !self.workspaces.trusted().iter().any(|r| r == root) {
            return Err(EngineError::McpServerNotFound {
                id: workspace.to_owned(),
            });
        }
        let engine = self.workspaces.open(root).await?;
        engine.trusted_gate().await?;
        Ok(engine)
    }

    /// The answer of tool `def` once its arguments and workspace pass the checks.
    async fn run(&self, def: &ToolDef, args: &Value, cx: &CallCx) -> Result<Answer, EngineError> {
        check_args(&def.input_schema, args)?;
        let engine = match args.get("workspace").and_then(Value::as_str) {
            Some(workspace) => Some(self.engine_of(workspace).await?),
            None => None,
        };
        match (def.name.as_str(), engine) {
            ("list_collections", Some(engine)) => read::list_collections(&engine, args).await,
            ("get_request", Some(engine)) => read::get_request(&engine, args).await,
            ("send_request", Some(engine)) => send::send_request(self, &engine, args, cx).await,
            _ => read::list_workspaces(self).await,
        }
    }
}

impl Tools for Toolbox {
    fn list(&self) -> Vec<ToolDef> {
        self.defs.clone()
    }

    fn call(
        &self,
        name: &str,
        args: Value,
        cx: CallCx,
    ) -> BoxFuture<'_, Result<ToolResult, CallError>> {
        let Some(def) = self.defs.iter().find(|d| d.name == name) else {
            let name = name.to_owned();
            return Box::pin(async move { Err(CallError::UnknownTool(name)) });
        };
        Box::pin(async move {
            let started = Instant::now();
            let workspace = args.get("workspace").and_then(Value::as_str);
            let workspace = workspace.map(str::to_owned);
            let answer = match self.run(def, &args, &cx).await {
                Ok(answer) => answer,
                Err(e) => Answer::failed(&e),
            };
            let code = (answer.result.as_ref())
                .filter(|r| r.is_error)
                .and_then(|r| r.structured.get("code"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            self.activity.record(McpActivity {
                seq: 0,
                at_ms: now_ms(),
                client: cx.client,
                tool: def.name.clone(),
                workspace,
                request: answer.request,
                outcome: answer.outcome,
                code,
                status: answer.status,
                elapsed_ms: millis(started.elapsed().as_millis()),
                in_app: cx.origin.is_some(),
            });
            // A cancelled call has no answer.
            answer
                .result
                .ok_or_else(|| CallError::InvalidParams("cancelled".to_owned()))
        })
    }
}

/// A tool's result (none once cancelled) and what the activity log records of it.
struct Answer {
    result: Option<ToolResult>,
    request: Option<String>,
    outcome: McpOutcome,
    status: Option<u16>,
}

impl Answer {
    fn ok(structured: Value, request: Option<String>) -> Self {
        Self {
            result: Some(ToolResult {
                structured,
                is_error: false,
            }),
            request,
            outcome: McpOutcome::Ok,
            status: None,
        }
    }

    /// The masked exchange of a send of `request` answered with `status`.
    fn sent(structured: Value, request: String, status: u16) -> Self {
        Self {
            status: Some(status),
            ..Self::ok(structured, Some(request))
        }
    }

    /// `e` as the `{code, args, message}` of an error result.
    fn failed(e: &EngineError) -> Self {
        Self {
            result: Some(ToolResult {
                structured: json!({"code": e.code(), "args": e.args(), "message": e.to_string()}),
                is_error: true,
            }),
            request: None,
            outcome: McpOutcome::Error,
            status: None,
        }
    }

    /// `e` as the error result of a send of `request` that did not complete.
    fn refused(e: &EngineError, request: String, outcome: McpOutcome) -> Self {
        Self {
            request: Some(request),
            outcome,
            ..Self::failed(e)
        }
    }

    /// A send of `request` cancelled by its caller.
    fn cancelled(request: String) -> Self {
        Self {
            result: None,
            request: Some(request),
            outcome: McpOutcome::Cancelled,
            status: None,
        }
    }
}

/// Whether requests of `kind` can be read and sent: the kinds with a one-shot snippet.
fn kind_supported(kind: RequestKind) -> bool {
    !matches!(
        kind,
        RequestKind::Websocket
            | RequestKind::Grpc
            | RequestKind::Mcp
            | RequestKind::Socketio
            | RequestKind::Mqtt
    )
}

/// The serde name of `kind` (`"http"`, `"websocket"`, …).
fn kind_name(kind: RequestKind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The environment `given` names by id or name, else the selected one;
/// `mcp_server.not_found` when `given` matches none.
async fn environment(
    engine: &Engine,
    given: Option<&str>,
) -> Result<Option<Environment>, EngineError> {
    let snapshot = engine.environments().await?;
    let mut environments = snapshot.environments.into_iter();
    match given {
        Some(given) => environments
            .find(|env| env.name == given || env.id.to_string() == given)
            .map(Some)
            .ok_or_else(|| EngineError::McpServerNotFound {
                id: given.to_owned(),
            }),
        None => Ok(environments.find(|env| Some(env.id) == snapshot.active)),
    }
}

/// Checks `args` against an input schema of [`defs`]: only declared properties, each a
/// string (every property declared is one), and every required one present.
fn check_args(schema: &Value, args: &Value) -> Result<(), EngineError> {
    let invalid = |detail: String| EngineError::McpServerInvalidArguments { detail };
    let Some(given) = args.as_object() else {
        return Err(invalid("arguments are not an object".to_owned()));
    };
    for (key, value) in given {
        if schema["properties"].get(key).is_none() {
            return Err(invalid(format!("unknown argument {key}")));
        }
        if !value.is_string() {
            return Err(invalid(format!("{key} is not a string")));
        }
    }
    let required = schema["required"].as_array().into_iter().flatten();
    match required
        .filter_map(Value::as_str)
        .find(|key| !given.contains_key(*key))
    {
        Some(missing) => Err(invalid(format!("missing argument {missing}"))),
        None => Ok(()),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| millis(d.as_millis()))
}

fn millis(ms: u128) -> u64 {
    u64::try_from(ms).unwrap_or(u64::MAX)
}

/// A closed object schema.
fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false,
    })
}

/// A string property described by `description`.
fn text(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

/// The four tools, in the order `tools/list` gives them.
fn defs() -> Vec<ToolDef> {
    let string = json!({"type": "string"});
    let integer = json!({"type": "integer", "minimum": 0});
    let boolean = json!({"type": "boolean"});
    let pairs = json!({"type": "array", "items": object(
        json!({"name": string, "value": string}),
        &["name", "value"],
    )});
    let workspace = text("Absolute root of a trusted workspace, as list_workspaces gives it.");
    let request_id = text("Id of a request node of list_collections.");
    let environment = text("Id or name of an environment; the selected one when left out.");
    let on_request = object(
        json!({"workspace": workspace, "request_id": request_id, "environment": environment}),
        &["workspace", "request_id"],
    );
    let read_only = json!({"readOnlyHint": true, "openWorldHint": false});

    let environments = json!({"type": "array", "items": object(
        json!({"id": string, "name": string, "active": boolean}),
        &["id", "name", "active"],
    )});
    let workspaces = json!({"type": "array", "items": object(
        json!({"workspace": string, "name": string, "environments": environments}),
        &["workspace", "name", "environments"],
    )});

    let mut node = object(
        json!({
            "id": string,
            "kind": {"enum": ["collection", "folder", "request"]},
            "name": string,
            "children": {"type": "array", "items": {"$ref": "#/$defs/node"}},
            "request_kind": string,
            "method": string,
            "url": string,
        }),
        &["id", "kind", "name"],
    );
    node["description"] = json!("A collection or folder with its children, or a request.");
    let mut collections = object(
        json!({
            "nodes": {"type": "array", "items": {"$ref": "#/$defs/node"}},
            "nextCursor": string,
        }),
        &["nodes"],
    );
    collections["$defs"] = json!({ "node": node });

    let request = object(
        json!({
            "request_id": string,
            "name": string,
            "request_kind": string,
            "method": string,
            "url": string,
            "headers": pairs,
            "params": pairs,
            "auth": {"type": "object"},
            "body": {"type": "object"},
            "unsaved": boolean,
        }),
        &[
            "request_id",
            "request_kind",
            "name",
            "method",
            "url",
            "headers",
            "params",
            "auth",
            "body",
            "unsaved",
        ],
    );

    let sent = object(
        json!({
            "status": integer,
            "elapsed_ms": integer,
            "url": string,
            "headers": pairs,
            "body": string,
            "body_size": integer,
            "truncated": boolean,
            "binary": boolean,
            "content_type": {"type": ["string", "null"]},
        }),
        &[
            "status",
            "elapsed_ms",
            "url",
            "headers",
            "body_size",
            "truncated",
            "binary",
            "content_type",
        ],
    );

    vec![
        ToolDef {
            name: "list_workspaces".to_owned(),
            title: "List workspaces".to_owned(),
            description: "Lists the trusted Sendrook workspaces with their environments \
                          and which one is selected."
                .to_owned(),
            input_schema: object(json!({}), &[]),
            output_schema: object(json!({"workspaces": workspaces}), &["workspaces"]),
            annotations: read_only.clone(),
        },
        ToolDef {
            name: "list_collections".to_owned(),
            title: "List collections".to_owned(),
            description: "Lists the collections, folders and requests of a workspace as a \
                          tree. Request URLs have credentials masked. A page holds up to \
                          200 requests with their parents; pass nextCursor as cursor for \
                          the next page."
                .to_owned(),
            input_schema: object(
                json!({
                    "workspace": workspace,
                    "query": text("Keeps only the requests whose name or URL contains this text, ignoring case."),
                    "cursor": text("The nextCursor of the previous page."),
                }),
                &["workspace"],
            ),
            output_schema: collections,
            annotations: read_only.clone(),
        },
        ToolDef {
            name: "get_request".to_owned(),
            title: "Get a request".to_owned(),
            description: "Reads a request as it is being edited, unsaved changes included, \
                          with secrets and credentials masked."
                .to_owned(),
            input_schema: on_request.clone(),
            output_schema: request,
            annotations: read_only,
        },
        ToolDef {
            name: "send_request".to_owned(),
            title: "Send a request".to_owned(),
            description: "Sends a request of a workspace as it is being edited, after the user \
                          allows it in Sendrook, and returns the response with secrets masked."
                .to_owned(),
            input_schema: on_request,
            output_schema: sent,
            annotations: json!({
                "readOnlyHint": false,
                "destructiveHint": true,
                "idempotentHint": false,
                "openWorldHint": true,
            }),
        },
    ]
}
