use std::collections::BTreeMap;
use std::io;
use std::path::PathBuf;

use sendrook_auth::AuthError;
use sendrook_grpc::error::GrpcError;
use sendrook_http::HttpError;
use sendrook_import::{FormatError, ImportError};
use sendrook_mcp::error::McpError;
use sendrook_model::protocol_api::ProtocolError;
use sendrook_model::{
    Diagnostic, FilterLanguage, Id, PromptField, RequestKind, ScriptCensus, TrustOrigin,
};
use sendrook_script::{Limits, Phase, ScriptError};
use sendrook_soap::error::SoapError;
use sendrook_spec::SpecError;
use sendrook_workspace::WorkspaceError;

use sendrook_storage::SecretError;

/// Failure of an engine call; `code()` is the stable identifier and `args()` the
/// values its localized message interpolates. Wrapped errors keep their own codes.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error(transparent)]
    Workspace(#[from] WorkspaceError),
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error(transparent)]
    Format(#[from] FormatError),
    #[error(transparent)]
    Grpc(#[from] GrpcError),
    #[error(transparent)]
    Mcp(#[from] McpError),
    #[error(transparent)]
    Soap(#[from] SoapError),
    #[error(transparent)]
    Spec(#[from] SpecError),
    /// An error of a registry protocol: its code, args and message as it reports them.
    #[error("{}", .0.message)]
    Protocol(ProtocolError),
    #[error("item {0} not found")]
    NotFound(Id),
    #[error("no workspace or request file is open")]
    NoWorkspace,
    #[error("blocking call inside an async runtime; await the async variant instead")]
    BlockingInAsync,
    #[error("cannot start the async runtime: {0}")]
    Runtime(io::Error),
    #[error("internal error: {0}")]
    Internal(String),
    #[error("{} is outside the workspace", path.display())]
    PathOutside { path: PathBuf },
    #[error("the workspace is read-only")]
    ReadOnly,
    #[error("cannot move an item there")]
    InvalidMove,
    #[error("the deleted items can no longer be restored")]
    UndoExpired,
    #[error("no response for this tab")]
    NoResponse,
    #[error("invalid regular expression: {reason}")]
    BadRegex { reason: String },
    #[error("{}:{line}:{column}: invalid settings file", path.display())]
    SettingsParse {
        path: PathBuf,
        line: usize,
        column: usize,
    },
    #[error("invalid tab id {tab:?}")]
    InvalidTab { tab: String },
    #[error("the settings changed since they were read")]
    StaleRevision,
    #[error("invalid shortcut for {command}")]
    ShortcutInvalid { command: String },
    #[error("the shortcut of {command} is already used by {other}")]
    ShortcutConflict { command: String, other: String },
    #[error("the tab cannot be moved to another window")]
    TransferFailed,
    #[error("the tab transfer expired")]
    TransferExpired,
    #[error("the tab belongs to another window")]
    TabNotOwned,
    #[error("invalid JSON at line {line}, column {column}")]
    InvalidJson { line: usize, column: usize },
    #[error("invalid {} filter: {reason}", language_name(*language))]
    InvalidFilter {
        language: FilterLanguage,
        reason: String,
    },
    #[error("the filter failed: {reason}")]
    FilterRuntime { reason: String },
    #[error("this response body cannot be filtered or compared")]
    UnsupportedBody,
    #[error("the response is no longer available")]
    SnapshotMissing,
    #[error("the result document is no longer available")]
    DocumentMissing,
    #[error("a job with this id is already running")]
    JobExists,
    #[error("the filter or comparison took too long")]
    TransformTimeout,
    #[error("example {id} not found")]
    ExampleNotFound { id: Id },
    #[error("invalid example name")]
    ExampleInvalidName,
    #[error("example file {} is missing", path.display())]
    ExampleAssetMissing { path: PathBuf },
    #[error("only http and https links can be opened")]
    InvalidLink,
    #[error("console entry {id} not found")]
    ConsoleMissing { id: Id },
    #[error("more than {limit} bytes to copy")]
    ConsoleLimit { limit: usize },
    #[error("some variables must be entered before sending")]
    PromptRequired(Vec<PromptField>),
    /// The warnings that stopped the send (args: only their `count`).
    #[error("{} template problems in strict mode", warnings.len())]
    Strict { warnings: Vec<Diagnostic> },
    #[error("more than one request matches {reference:?}")]
    ChainAmbiguous { reference: String },
    #[error("request dependency cycle: {path}")]
    ChainCycle { path: String },
    #[error("sending {reference:?} failed ({code})")]
    ChainFailed { reference: String, code: String },
    #[error("environment {0:?} not found")]
    EnvNotFound(String),
    #[error("more than one environment matches {0:?}")]
    EnvAmbiguous(String),
    #[error("an environment named {0:?} already exists")]
    EnvDuplicateName(String),
    #[error("invalid environment name")]
    EnvInvalidName,
    #[error("the environment has no variable {name:?}")]
    EnvVariableNotFound { name: String },
    #[error("secret variable {name:?} has no local value")]
    EnvLocalSecret { name: String },
    #[error("the variables changed since they were read")]
    StaleVarsRevision,
    #[error("invalid env file {path}")]
    EnvFileInvalid { path: String, line: Option<u32> },
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("{key:?} is not a secret variable")]
    SecretNotSecret { key: String },
    #[error("a variable named {name:?} already exists and is not secret")]
    SecretNameTaken { name: String },
    #[error("the selection does not match the field text")]
    SecretSpanInvalid,
    #[error("OAuth 2.0 sign-in required")]
    OAuth2LoginRequired,
    #[error("the OAuth 2.0 token request failed ({status}): {error}")]
    OAuth2TokenFailed { status: u16, error: String },
    #[error("the OAuth 2.0 sign-in timed out")]
    OAuth2Timeout,
    #[error("the OAuth 2.0 callback URL must be a loopback http URL")]
    OAuth2CallbackUnsupported,
    #[error("the OAuth 2.0 sign-in was denied")]
    OAuth2Denied,
    #[error("the OAuth 2.0 device code expired")]
    OAuth2Expired,
    #[error("unknown sign-in flow")]
    FlowUnknown,
    #[error("the cookies changed since they were read")]
    CookiesStaleRevision,
    #[error("invalid cookie file: {reason}")]
    CookiesInvalidFile { reason: String },
    #[error("the import is larger than {limit} bytes")]
    ImportTooLarge { limit: u64 },
    #[error("cannot read {path}")]
    ImportUnreadable { path: String },
    #[error("the import preview expired")]
    ImportPreviewExpired,
    #[error("more than {limit} files to import")]
    ImportTooManyFiles { limit: u32 },
    #[error("the files to import are larger than {limit} bytes together")]
    ImportBatchTooLarge { limit: u64 },
    #[error("nothing to import")]
    ImportNoSources,
    #[error("no item selected to import")]
    ImportNothingSelected,
    #[error("no item {key} in the import preview")]
    ImportUnknownItem { key: String },
    #[error("only a request can be exported as a snippet")]
    ExportNotARequest,
    #[error("only a collection or folder can be exported")]
    ExportNotAContainer,
    #[error("{path} is not a request, folder or collection")]
    ExportNotAnItem { path: String },
    #[error("cannot write {path}")]
    ExportWrite { path: String },
    #[error("{} is open in a window", path.display())]
    WorkspaceInUse { path: PathBuf },
    #[error("{} already exists", path.display())]
    WorkspaceMoveTargetExists { path: PathBuf },
    #[error("invalid workspace name")]
    WorkspaceInvalidName,
    #[error("{}: the Trash is unavailable, nothing was deleted", path.display())]
    WorkspaceTrashUnavailable { path: PathBuf },
    #[error("{} is not in the recent workspaces", path.display())]
    WorkspaceNotRecent { path: PathBuf },
    #[error("history is unavailable: {reason}")]
    HistoryUnavailable { reason: String },
    #[error("the history database version {found} is newer than the known version {known}")]
    HistoryTooNew { found: i64, known: i64 },
    #[error("history database error: {0}")]
    HistoryIo(String),
    #[error("history entry {id} not found")]
    HistoryNotFound { id: Id },
    #[error("the parent {id} of the saved request does not exist")]
    HistoryParentMissing { id: Id },
    #[error("the history entry {id} of the compared response is gone")]
    ResponseHistoryMissing { id: Id },
    #[error("{field} must be between {min} and {max}")]
    InvalidHistoryLimit { field: String, min: u64, max: u64 },
    #[error("{path} cannot hold the data folder: {reason}")]
    InvalidDataDir { path: String, reason: String },
    #[error("{count} unsaved requests must be saved or discarded first")]
    DataDirUnsaved { count: usize },
    #[error("the workspace {name} has {} scripts and is not trusted", census.total)]
    TrustRequired {
        census: ScriptCensus,
        origin: TrustOrigin,
        name: String,
    },
    /// A script of `phase` stopped the send, under the `limits` of its job.
    #[error("{error}")]
    Script {
        error: ScriptError,
        phase: Phase,
        limits: Limits,
    },
    #[error("{path}: data files must be .csv or .json, not .{extension}")]
    RunDataUnsupported { path: String, extension: String },
    #[error("cannot read the data file {path}: {message}")]
    RunDataIo { path: String, message: String },
    #[error("{path}:{line}{}: {message}", .column.map(|c| format!(":{c}")).unwrap_or_default())]
    RunDataInvalid {
        path: String,
        line: u32,
        column: Option<u32>,
        message: String,
    },
    #[error("the data file {path} has no rows")]
    RunDataEmpty { path: String },
    #[error("folder {name} not found in the run target")]
    RunFolderNotFound { name: String },
    #[error("request {id} is not in the run target")]
    RunRequestNotInTarget { id: Id },
    #[error("{path} is not a workspace, collection, folder or request")]
    RunNotATarget { path: String },
    #[error("iterations must be at least 1, not {value}")]
    RunIterationsInvalid { value: u32 },
    #[error("a run is already going in this window")]
    RunBusy,
    #[error("there is no finished run to export")]
    RunNoReport,
    #[error("cannot write the report {path}: {message}")]
    RunReportWrite { path: String, message: String },
    #[error("invalid load setting {field}")]
    LoadInvalid { field: String },
    #[error("load setting {field} is above its limit {max} (use --no-limits)")]
    LoadCapExceeded { field: String, max: String },
    #[error("invalid duration {value}")]
    LoadDurationInvalid { value: String },
    #[error("invalid threshold {value}")]
    LoadThresholdInvalid { value: String },
    #[error("this report cannot be written as {kind}")]
    ReportUnsupported { kind: String },
    #[error("a load test is already going in this window")]
    LoadBusy,
    #[error("there is no finished load test to export")]
    LoadNoReport,
    #[error("invalid schedule {value}")]
    ScheduleInvalid { value: String },
    #[error("monitor run of {target} ({environment}) failed: {cause}, {streak} in a row")]
    MonitorFailed {
        target: String,
        environment: String,
        cause: String,
        streak: String,
    },
    #[error("a name is required")]
    SavedNameRequired,
    #[error("no saved item with id {id}")]
    SavedNotFound { id: String },
    #[error("no recorded run with id {id}")]
    RunHistoryNotFound { id: String },
    #[error("GraphQL variables are not valid JSON at {line}:{column}")]
    GraphqlVariablesInvalid { line: usize, column: usize },
    #[error("GraphQL introspection failed ({status}): {message}")]
    GraphqlIntrospectionFailed { status: u16, message: String },
    #[error("GraphQL schema of {bytes} bytes is above the limit of {max}")]
    GraphqlSchemaTooLarge { bytes: u64, max: u64 },
    #[error("message is not valid JSON at {line}:{column}")]
    WsJsonInvalid { line: usize, column: usize },
    #[error("binary message is not valid base64")]
    WsBinaryInvalid,
    #[error("message of {bytes} bytes is above the limit of {max}")]
    WsMessageTooLarge { bytes: u64, max: u64 },
    #[error("not an event stream: status {status}, content type {content_type}")]
    SseBadResponse { status: u16, content_type: String },
    #[error("event of {bytes} bytes is above the limit of {max}")]
    SseEventTooLarge { bytes: u64, max: u64 },
    #[error("a session is already open in this tab")]
    SessionBusy,
    #[error("no session is open in this tab")]
    SessionNotOpen,
    #[error("this session only receives messages")]
    SessionReceiveOnly,
    #[error("invalid close code {code}")]
    SessionCloseCodeInvalid { code: u16 },
    #[error("message {seq} is no longer in the log")]
    SessionMessageNotFound { seq: u64 },
    #[error("a {} request cannot be sent this way", kind_name(*kind))]
    SendKindUnsupported { kind: RequestKind },
    /// `send.kind_unsupported` of a GraphQL subscription, which only opens a session.
    #[error("a GraphQL subscription cannot be sent this way")]
    SendSubscriptionUnsupported,
    #[error("a {} request cannot be exported this way", kind_name(*kind))]
    ExportKindUnsupported { kind: RequestKind },
    #[error("the GraphQL document has no operation named {name}")]
    GraphqlOperationNotFound { name: String },
    #[error("the init payload is not a JSON object at {line}:{column}")]
    GraphqlInitPayloadInvalid { line: usize, column: usize },
    #[error("no connection_ack within {ms} ms")]
    GraphqlAckTimeout { ms: u64 },
    #[error("subscription rejected ({code}): {reason}")]
    GraphqlSubscriptionRejected { code: u16, reason: String },
    #[error("subscription error: {message}")]
    GraphqlSubscriptionError { message: String },
    #[error("Socket.IO handshake failed with status {status}")]
    SioHandshakeFailed { status: u16 },
    #[error("invalid Engine.IO open packet")]
    SioOpenInvalid,
    #[error("Socket.IO connect error: {message}")]
    SioConnectError { message: String },
    #[error("Socket.IO connect not accepted within {ms} ms")]
    SioConnectTimeout { ms: u64 },
    #[error("no Socket.IO ping for {ms} ms")]
    SioPingTimeout { ms: u64 },
    #[error("invalid Socket.IO packet: {preview}")]
    SioPacketInvalid { preview: String },
    #[error("invalid Socket.IO emit: {reason}")]
    SioEmitInvalid { reason: &'static str },
    #[error("packet of {bytes} bytes is above the server limit of {max}")]
    SioPayloadTooLarge { bytes: u64, max: u64 },
    #[error("the auth payload is not a JSON object at {line}:{column}")]
    SioAuthInvalid { line: usize, column: usize },
    #[error("this session does not support {cmd}")]
    SessionCmdUnsupported { cmd: &'static str },
    #[error("fetching the WSDL {location} failed with status {status}")]
    SoapWsdlFetchFailed { location: String, status: u16 },
    #[error("the request has no WSDL")]
    SoapWsdlMissing,
    #[error("the spec changed since the preview")]
    SpecSyncExpired,
    #[error("a request the sync touches changed or moved since the preview")]
    SpecSyncStale,
    #[error("port {port} is already in use")]
    MockPortInUse { port: u16 },
    #[error("cannot listen on 127.0.0.1:{port}: {message}")]
    MockBindFailed { port: u16, message: String },
    #[error("mock server {id} was not found")]
    MockNotFound { id: Id },
    #[error("mock server {id} is already running")]
    MockAlreadyRunning { id: Id },
    /// `field` is `latency_ms` or `error_rate`.
    #[error("invalid {field}: latency is 0 to 60000 ms, error rate 0 to 100 %")]
    MockInvalidKnobs { field: &'static str },
    #[error("Git is not installed. Install Git to use source control.")]
    GitNotInstalled,
    #[error("This workspace is not in a Git repository.")]
    GitNotARepo,
    /// `step` is the Git command that failed (`switch`, `pull`, …); `message` its output.
    #[error("Git {step} failed: {message}")]
    GitCommandFailed { step: String, message: String },
    #[error("Git could not sign in to the remote: {message}")]
    GitAuthFailed { message: String },
    #[error("Branch {branch} has no upstream branch.")]
    GitNoUpstream { branch: String },
    #[error("Nothing is staged to commit.")]
    GitNothingToCommit,
    #[error("Write a commit message first.")]
    GitEmptyMessage,
    #[error("Git does not know who you are. Set user.name and user.email in Git first.")]
    GitIdentityMissing,
    #[error("The Git operation was cancelled.")]
    GitCancelled,
    #[error("Could not read the Git repository: {message}")]
    GitReadFailed { message: String },
    #[error("{path} has no merge conflict.")]
    GitNotConflicted { path: String },
    /// `missing` fields still have no side chosen.
    #[error("Choose a side for every field first ({missing} left).")]
    GitResolveIncomplete { missing: usize },
    #[error("The theme file is not valid JSON (line {line}, column {column}).")]
    ColorThemeSyntax { line: u64, column: u64 },
    #[error("This theme file uses an unsupported format: {schema}.")]
    ColorThemeSchemaUnsupported { schema: String },
    #[error("The theme file has no name.")]
    ColorThemeNameMissing,
    #[error("The theme file has neither a light nor a dark version.")]
    ColorThemeNoVariant,
    #[error("The theme file is too large ({bytes} bytes, at most {max}).")]
    ColorThemeTooLarge { bytes: u64, max: u64 },
    #[error("Theme {id} is not installed.")]
    ColorThemeNotFound { id: String },
    #[error("Built-in themes cannot be removed.")]
    ColorThemeBuiltinReadonly { id: String },
    #[error("Themes cannot be installed: there is no settings folder.")]
    ColorThemeNoStore,
    #[error("{path} is a snippet, not a request template.")]
    TemplateNotRequest { path: String },
    #[error("Snippet {path} has no headers to insert.")]
    TemplateNoHeaders { path: String },
    #[error("No plugin manifest was found in {file}.")]
    PluginManifestMissing { file: String },
    #[error("The plugin manifest in {file} is not valid ({reason}).")]
    PluginManifestInvalid { file: String, reason: String },
    #[error(
        "This plugin needs plugin interface version {abi}, which this Sendrook does not support."
    )]
    PluginAbiUnsupported { abi: u32 },
    #[error("The plugin does not provide {export}.")]
    PluginExportMissing { export: String },
    #[error("The plugin asks for {import}, which plugins cannot use.")]
    PluginImportUnknown { import: String },
    #[error("The plugin file is not a valid WebAssembly module ({reason}).")]
    PluginInvalidModule { reason: String },
    #[error("{path} is a link or not a regular file and cannot be installed.")]
    PluginPathUnsafe { path: String },
    #[error("{file} is too large ({bytes} bytes, at most {max}).")]
    PluginTooLarge { file: String, bytes: u64, max: u64 },
    #[error("A plugin with id {plugin} is already installed.")]
    PluginExists { plugin: String },
    #[error("Plugins cannot be installed: there is no settings folder.")]
    PluginNoStore,
    #[error("Variable prefix {prefix} is already used by plugin {plugin}.")]
    PluginPrefixTaken { prefix: String, plugin: String },
    #[error("Template function {name} is already provided by plugin {plugin}.")]
    PluginFunctionTaken { name: String, plugin: String },
    #[error("Plugin {plugin} is not installed.")]
    PluginNotInstalled { plugin: String },
    #[error("Plugin {plugin} is not enabled.")]
    PluginDisabled { plugin: String },
    #[error("Review the permissions of plugin {plugin} before enabling it.")]
    PluginApprovalRequired { plugin: String },
    #[error("Plugin {plugin} has no auth type {auth_type}.")]
    PluginAuthTypeMissing { plugin: String, auth_type: String },
    #[error("Plugin {plugin} failed: {message}")]
    PluginFailed { plugin: String, message: String },
    #[error("Plugin {plugin} returned data Sendrook cannot read ({reason}).")]
    PluginAbi { plugin: String, reason: String },
    #[error("Plugin {plugin} did not finish within {ms} ms.")]
    PluginTimeout { plugin: String, ms: u64 },
    #[error("Plugin {plugin} needed more than {max} bytes of memory.")]
    PluginMemory { plugin: String, max: u64 },
    #[error("Plugin {plugin} was cancelled.")]
    PluginCancelled { plugin: String },
    #[error("Plugin {plugin} stopped with an error ({reason}).")]
    PluginTrap { plugin: String, reason: String },
    #[error("Plugin {plugin} sent more than {max} requests in one call.")]
    PluginNetworkLimit { plugin: String, max: u64 },
    #[error("The assistant is off. Choose a provider in Settings.")]
    AiDisabled,
    #[error("No API key is saved for {provider}.")]
    AiKeyMissing { provider: String },
    #[error("Enter a model name for {provider} in Settings.")]
    AiModelMissing { provider: String },
    #[error("Type a question first.")]
    AiQuestionEmpty,
    #[error("Enter a base URL for {provider} in Settings.")]
    AiEndpointMissing { provider: String },
    #[error("The header {name} cannot be a custom header; credentials go in the API key field.")]
    AiHeaderInvalid { name: String },
    #[error("The idle timeout must be between 1 and 3600 seconds, not {secs}.")]
    AiTimeoutInvalid { secs: String },
    #[error("The base URL {url} is not valid.")]
    AiEndpointInvalid { url: String },
    #[error("An API key is only sent over HTTPS; {url} uses plain HTTP.")]
    AiEndpointInsecure { url: String },
    #[error("The provider rejected the API key.")]
    AiKeyInvalid,
    #[error("The provider has no model named {model}.")]
    AiModelNotFound { model: String },
    /// `retry_after` = seconds from the provider, `"0"` when it gave none.
    #[error("The provider is rate limiting requests (retry after {retry_after} s).")]
    AiRateLimited { retry_after: String },
    #[error("The provider answered {status}: {message}")]
    AiProviderError { status: String, message: String },
    #[error("Could not reach {endpoint} ({cause}).")]
    AiUnreachable { endpoint: String, cause: String },
    #[error("The provider did not answer in time ({phase}, {secs} s).")]
    AiTimeout { phase: String, secs: String },
    #[error("This preview is out of date. Review it again.")]
    AiPreviewExpired,
    #[error("The assistant is already answering in this window.")]
    AiBusy,
    /// Raised as a warning `Diagnostic` on an artifact, or as an error by `open_unsaved`.
    #[error("The suggested {kind} could not be used ({reason}).")]
    AiInvalidOutput { kind: String, reason: String },
    /// Raised as a warning `Diagnostic` of a model list.
    #[error("Could not list models from {provider} ({cause}). You can still type model names.")]
    AiModelsUnavailable { provider: String, cause: String },
    #[error("Agent mode is not available here.")]
    AiToolsUnavailable,
    #[error("The model {model} does not accept tools. Turn Agent off or choose another model.")]
    AiToolsUnsupported { model: String },
    #[error("The assistant stopped after {max} steps. Ask again to continue.")]
    AiAgentRoundLimit { max: u8 },
    #[error(
        "This conversation is too long to send (over {limit} bytes). Start a new conversation."
    )]
    AiConversationTooLong { limit: usize },
    #[error("This conversation has ended. Start a new conversation.")]
    AiConversationMissing,
    #[error("The model sent tool input over {limit} bytes; nothing was run.")]
    AiToolArgsTooLong { limit: usize },
    #[error("The model asked for more than {max} tools at once; the rest were skipped.")]
    AiToolCallsLimit { max: usize },
    #[error("Port {port} is already in use. Pick another port for the MCP server.")]
    McpServerPortInUse { port: u16 },
    #[error("The MCP server could not listen on port {port}: {reason}")]
    McpServerBindFailed { port: u16, reason: String },
    #[error("Port {port} can't be used. Pick a port from 1024 to 65535.")]
    McpServerPortInvalid { port: u16 },
    #[error("No system keychain is available, so the MCP server can't keep its access token.")]
    McpServerTokenUnavailable,
    #[error("Sendrook rejected the access token. Copy the current token from Settings, Assistant.")]
    McpServerTokenRejected,
    #[error("The Sendrook app isn't reachable on port {port}.")]
    McpServerAppUnreachable { port: u16 },
    #[error("You denied sending {request}.")]
    McpServerPermissionDenied { request: String },
    #[error("Nobody answered the request to send {request} within {seconds} seconds.")]
    McpServerPermissionTimeout { request: String, seconds: u64 },
    #[error("Sending needs an open Sendrook window to ask you first.")]
    McpServerPermissionUnavailable,
    #[error("Too many sends are waiting for your answer. Try again later.")]
    McpServerBusy,
    /// `kind` is the serde name of the `RequestKind`.
    #[error("Requests of kind {kind} can't be read or sent through the MCP server.")]
    McpServerKindUnsupported { kind: String },
    #[error("Nothing found for {id}.")]
    McpServerNotFound { id: String },
    #[error("Invalid arguments: {detail}")]
    McpServerInvalidArguments { detail: String },
    #[error("Couldn't check for updates: {reason}")]
    UpdateCheckFailed { reason: String },
    #[error("No update is ready to install. Check for updates first.")]
    UpdateNotPending,
    #[error("Couldn't install the update: {reason}")]
    UpdateInstallFailed { reason: String },
    #[error("The update's signature is not valid; it was not installed.")]
    UpdateSignatureInvalid,
}

/// The `kind` arg of a refused or skipped GraphQL subscription (not a `RequestKind`).
pub(crate) const SUBSCRIPTION_KIND: &str = "graphql_subscription";

/// The name of `kind` in messages, as written in request files.
pub(crate) fn kind_name(kind: RequestKind) -> &'static str {
    match kind {
        RequestKind::Http => "http",
        RequestKind::Graphql => "graphql",
        RequestKind::Websocket => "websocket",
        RequestKind::Sse => "sse",
        RequestKind::Grpc => "grpc",
        RequestKind::Mcp => "mcp",
        RequestKind::Socketio => "socketio",
        RequestKind::Mqtt => "mqtt",
        RequestKind::Soap => "soap",
    }
}

/// The name of `language` in messages, as in `FilterSpec`.
fn language_name(language: FilterLanguage) -> &'static str {
    match language {
        FilterLanguage::JsonPath => "json_path",
        FilterLanguage::Jq => "jq",
    }
}

/// Every code `EngineError::code` can return (excluding the placeholder and the
/// codes listed in [`WARNING_CODES`]).
pub const ERROR_CODES: &[&str] = &[
    "http.invalid_url",
    "http.invalid_request",
    "http.read_file",
    "http.dns",
    "http.connect",
    "http.tls",
    "http.timeout",
    "http.io",
    "http.protocol",
    "http.too_many_redirects",
    "http.proxy",
    "http.body",
    "http.pac",
    "http.proxy_auth",
    "workspace.parse",
    "workspace.io",
    "workspace.format_too_new",
    "workspace.not_found",
    "workspace.serialize",
    "workspace.path_outside",
    "workspace.read_only",
    "workspace.in_use",
    "workspace.move_target_exists",
    "workspace.invalid_name",
    "workspace.trash_unavailable",
    "workspace.not_recent",
    "import.curl_not_curl",
    "import.curl_syntax",
    "import.curl_missing_url",
    "import.unknown_format",
    "import.empty",
    "import.json",
    "import.yaml",
    "import.unsupported_version",
    "import.invalid",
    "import.bru_syntax",
    "import.too_large",
    "import.unreadable",
    "import.preview_expired",
    "import.too_many_files",
    "import.batch_too_large",
    "import.no_sources",
    "import.nothing_selected",
    "import.unknown_item",
    "export.not_a_request",
    "export.not_a_container",
    "export.not_an_item",
    "export.write",
    "format.json_invalid",
    "format.xml_invalid",
    "engine.not_found",
    "engine.no_workspace",
    "engine.blocking_in_async",
    "engine.runtime",
    "engine.internal",
    "engine.invalid_move",
    "engine.undo_expired",
    "engine.no_response",
    "engine.bad_regex",
    "engine.settings_parse",
    "engine.invalid_tab",
    "engine.console_missing",
    "engine.console_limit",
    "settings.stale_revision",
    "settings.shortcut_invalid",
    "settings.shortcut_conflict",
    "window.transfer_failed",
    "window.transfer_expired",
    "window.tab_not_owned",
    "response.invalid_json",
    "response.invalid_filter",
    "response.filter_runtime",
    "response.unsupported_body",
    "response.snapshot_missing",
    "response.document_missing",
    "response.job_exists",
    "transform.timeout",
    "example.not_found",
    "example.invalid_name",
    "example.asset_missing",
    "app.invalid_link",
    "template.prompt_required",
    "template.strict",
    "template.chain_ambiguous",
    "template.chain_cycle",
    "template.chain_failed",
    "env.not_found",
    "env.ambiguous",
    "env.duplicate_name",
    "env.invalid_name",
    "env.variable_not_found",
    "env.local_secret",
    "vars.stale_revision",
    "vars.env_file_invalid",
    "auth.digest_challenge_invalid",
    "auth.jwt_key_invalid",
    "auth.jwt_claims_invalid",
    "auth.sigv4_invalid",
    "auth.oauth1_invalid",
    "auth.oauth2_state_mismatch",
    "auth.unsupported",
    "secret.store_unavailable",
    "secret.locked",
    "secret.bad_passphrase",
    "secret.backend",
    "secret.not_secret",
    "secret.name_taken",
    "secret.span_invalid",
    "auth.oauth2_login_required",
    "auth.oauth2_token_failed",
    "auth.oauth2_timeout",
    "auth.oauth2_callback_unsupported",
    "auth.oauth2_denied",
    "auth.oauth2_expired",
    "auth.flow_unknown",
    "cookies.stale_revision",
    "cookies.invalid_file",
    "history.unavailable",
    "history.too_new",
    "history.io",
    "history.not_found",
    "history.parent_missing",
    "response.history_missing",
    "settings.invalid_history_limit",
    "settings.invalid_data_dir",
    "settings.data_dir_unsaved",
    "script.error",
    "script.timeout",
    "script.memory",
    "script.cancelled",
    "workspace.trust_required",
    "run.data_unsupported",
    "run.data_io",
    "run.data_invalid",
    "run.data_empty",
    "run.folder_not_found",
    "run.request_not_in_target",
    "run.not_a_target",
    "run.iterations_invalid",
    "run.busy",
    "run.no_report",
    "run.report_write",
    "assert.mismatch",
    "assert.no_match",
    "assert.header_missing",
    "assert.not_a_number",
    "assert.invalid_regex",
    "assert.schema_invalid",
    "assert.no_operation",
    "assert.spec_unsupported",
    "assert.file",
    "assert.body_too_large",
    "assert.not_json",
    "load.invalid",
    "load.cap_exceeded",
    "load.duration_invalid",
    "load.threshold_invalid",
    "report.unsupported",
    "load.busy",
    "load.no_report",
    "monitor.schedule_invalid",
    "monitor.failed",
    "saved.name_required",
    "saved.not_found",
    "run_history.not_found",
    "graphql.variables_invalid",
    "graphql.introspection_failed",
    "graphql.schema_too_large",
    "ws.handshake_failed",
    "ws.accept_invalid",
    "ws.subprotocol_invalid",
    "ws.json_invalid",
    "ws.binary_invalid",
    "ws.message_too_large",
    "sse.bad_response",
    "sse.event_too_large",
    "session.busy",
    "session.not_open",
    "session.receive_only",
    "session.close_code_invalid",
    "session.message_not_found",
    "send.kind_unsupported",
    "export.kind_unsupported",
    "http.cancelled",
    "grpc.h2_required",
    "grpc.reflection_unavailable",
    "grpc.proto_not_found",
    "grpc.proto_invalid",
    "grpc.method_not_found",
    "grpc.message_invalid",
    "grpc.metadata_invalid",
    "grpc.message_too_large",
    "grpc.compression_unsupported",
    "mcp.spawn_failed",
    "mcp.server_exited",
    "mcp.http_status",
    "mcp.rpc_error",
    "mcp.arguments_invalid",
    "mcp.timeout",
    "mcp.version_unsupported",
    "mcp.call_missing",
    "mcp.message_too_large",
    "graphql.operation_not_found",
    "graphql.init_payload_invalid",
    "graphql.ack_timeout",
    "graphql.subscription_rejected",
    "graphql.subscription_error",
    "sio.handshake_failed",
    "sio.open_invalid",
    "sio.connect_error",
    "sio.connect_timeout",
    "sio.ping_timeout",
    "sio.packet_invalid",
    "sio.emit_invalid",
    "sio.payload_too_large",
    "sio.auth_invalid",
    "session.cmd_unsupported",
    "mqtt.connect_refused",
    "mqtt.connack_timeout",
    "mqtt.packet_invalid",
    "mqtt.payload_too_large",
    "mqtt.ping_timeout",
    "mqtt.topic_invalid",
    "mqtt.filter_invalid",
    "mqtt.qos_invalid",
    "mqtt.client_id_required",
    "soap.wsdl_invalid",
    "soap.wsdl_unsupported",
    "soap.wsdl_fetch_failed",
    "soap.wsdl_too_large",
    "soap.wsdl_missing",
    "soap.operation_not_found",
    "soap.no_soap_port",
    "spec.not_found",
    "spec.path_invalid",
    "spec.exists",
    "spec.changed_on_disk",
    "spec.too_large",
    "spec.not_utf8",
    "spec.syntax",
    "spec.not_openapi",
    "spec.version_unsupported",
    "spec.sync_expired",
    "spec.sync_stale",
    "spec.sync_unknown_item",
    "spec.nothing_selected",
    "mock.port_in_use",
    "mock.bind_failed",
    "mock.not_found",
    "mock.already_running",
    "mock.invalid_knobs",
    "git.not_installed",
    "git.not_a_repo",
    "git.command_failed",
    "git.auth_failed",
    "git.no_upstream",
    "git.nothing_to_commit",
    "git.empty_message",
    "git.identity_missing",
    "git.cancelled",
    "git.read_failed",
    "git.not_conflicted",
    "git.resolve_incomplete",
    "color_theme.syntax",
    "color_theme.schema_unsupported",
    "color_theme.name_missing",
    "color_theme.no_variant",
    "color_theme.too_large",
    "color_theme.not_found",
    "color_theme.builtin_readonly",
    "color_theme.no_store",
    "request_template.not_found",
    "request_template.path_invalid",
    "request_template.exists",
    "request_template.name_invalid",
    "request_template.snippet_empty",
    "request_template.not_request",
    "request_template.no_headers",
    "request_template.parse",
    "plugin.manifest_missing",
    "plugin.manifest_invalid",
    "plugin.abi_unsupported",
    "plugin.export_missing",
    "plugin.import_unknown",
    "plugin.invalid_module",
    "plugin.path_unsafe",
    "plugin.too_large",
    "plugin.exists",
    "plugin.no_store",
    "plugin.prefix_taken",
    "plugin.function_taken",
    "plugin.not_installed",
    "plugin.disabled",
    "plugin.approval_required",
    "plugin.auth_type_missing",
    "plugin.failed",
    "plugin.abi",
    "plugin.timeout",
    "plugin.memory",
    "plugin.cancelled",
    "plugin.trap",
    "plugin.network_limit",
    "ai.disabled",
    "ai.key_missing",
    "ai.model_missing",
    "ai.question_empty",
    "ai.endpoint_missing",
    "ai.header_invalid",
    "ai.timeout_invalid",
    "ai.endpoint_invalid",
    "ai.endpoint_insecure",
    "ai.key_invalid",
    "ai.model_not_found",
    "ai.rate_limited",
    "ai.provider_error",
    "ai.unreachable",
    "ai.timeout",
    "ai.preview_expired",
    "ai.busy",
    "ai.tools_unavailable",
    "ai.tools_unsupported",
    "ai.agent_round_limit",
    "ai.conversation_too_long",
    "ai.conversation_missing",
    "ai.tool_args_too_long",
    "ai.tool_calls_limit",
    "mcp_server.port_in_use",
    "mcp_server.bind_failed",
    "mcp_server.port_invalid",
    "mcp_server.token_unavailable",
    "mcp_server.token_rejected",
    "mcp_server.app_unreachable",
    "mcp_server.permission_denied",
    "mcp_server.permission_timeout",
    "mcp_server.permission_unavailable",
    "mcp_server.busy",
    "mcp_server.kind_unsupported",
    "mcp_server.not_found",
    "mcp_server.invalid_arguments",
    "update.check_failed",
    "update.not_pending",
    "update.install_failed",
    "update.signature_invalid",
];

/// Every `Diagnostic` code (warnings) produced by the model, workspace, import and engine.
pub const WARNING_CODES: &[&str] = &[
    "workspace.format_too_new",
    "workspace.git_failed",
    "workspace.git_not_empty",
    "workspace.git_inside_repo",
    "workspace.order_missing_file",
    "workspace.duplicate_id",
    "import.curl_unsupported_option",
    "request.path_param_empty",
    "import.auth_unsupported",
    "import.auth_param_unmapped",
    "import.script_kept",
    "import.graphql_as_raw",
    "import.file_outside_workspace",
    "import.body_disabled",
    "import.resource_skipped",
    "import.template_tag",
    "import.var_flattened",
    "import.ref_cycle",
    "import.external_ref",
    "import.server_ignored",
    "import.example_truncated",
    "import.duplicate_id",
    "import.parent_cycle",
    "import.too_deep",
    "import.env_renamed",
    "import.global_exists",
    "import.block_kept",
    "import.bruno_secret_empty",
    "import.file_skipped",
    "import.credential_masked",
    "import.har_pseudo_headers",
    "import.har_file_part",
    "import.swagger_form_file",
    "export.credential_masked",
    "export.header_unsupported",
    "export.setting_unsupported",
    "export.auth_unsupported",
    "export.example_body_skipped",
    "export.field_dropped",
    "export.duplicate_operation",
    "export.file_content_skipped",
    "workspace.example_orphan",
    "workspace.example_asset_missing",
    "workspace.trash_unavailable",
    "template.undefined",
    "template.unknown_dynamic",
    "template.recursion",
    "template.chain_unknown",
    "template.chain_no_response",
    "template.chain_no_match",
    "template.chain_multiple",
    "template.chain_not_json",
    "template.invalid_response",
    "vars.env_line_invalid",
    "vars.env_file_unreadable",
    "vars.secret_unavailable",
    "vars.secret_in_file",
    "secret.plaintext",
    "auth.header_overridden",
    "response.not_decompressed",
    "history.write_failed",
    "history.masked_fields",
    "settings.data_dir_copy_failed",
    "settings.data_dir_cleanup_failed",
    "settings.data_dir_unavailable",
    "script.error",
    "script.timeout",
    "script.memory",
    "script.no_environment",
    "script.skipped_untrusted",
    "script.body_truncated",
    "script.logs_truncated",
    "workspace.script_kept",
    "import.assertion_kept",
    "export.assertions_dropped",
    "load.remote_target",
    "load.scripts_skipped",
    "session.post_skipped",
    "run.kind_skipped",
    "export.kind_skipped",
    "grpc.header_reserved",
    "grpc.auth_unsupported",
    "mcp.input_required",
    "mcp.list_truncated",
    "import.grpc_proto_not_imported",
    "sio.ack_timeout",
    "import.value_coerced",
    "mqtt.auth_unsupported",
    "mqtt.version_fallback",
    "mqtt.publish_lost",
    "soap.fault",
    "spec.schema_required",
    "spec.schema_unknown_field",
    "spec.schema_type",
    "spec.schema_enum",
    "spec.schema_empty",
    "spec.schema_pattern",
    "spec.schema_format",
    "spec.schema_invalid",
    "spec.operation_no_responses",
    "spec.ref_missing",
    "spec.ref_cycle",
    "spec.ref_external",
    "spec.operation_id_duplicate",
    "spec.path_param_undeclared",
    "spec.path_param_unused",
    "spec.path_param_not_required",
    "spec.path_param_empty",
    "spec.path_ambiguous",
    "spec.operation_no_success",
    "spec.response_no_description",
    "spec.summary_lowercase",
    "spec.operation_id_missing",
    "spec.tag_undefined",
    "spec.no_servers",
    "spec.component_unused",
    "spec.path_trailing_slash",
    "spec.info_no_description",
    "spec.sync_duplicate_link",
    "spec.sync_undo_stale",
    "mock.example_skipped",
    "workspace.git_conflict",
    "color_theme.unknown_key",
    "color_theme.invalid_color",
    "color_theme.invalid_font",
    "color_theme.low_contrast",
    "color_theme.missing",
    "color_theme.file_skipped",
    "request_template.parse",
    "request_template.credential_dropped",
    "plugin.permission_denied",
    "plugin.function_unknown",
    "plugin.changed",
    "plugin.missing",
    "ai.invalid_output",
    "ai.reply_truncated",
    "ai.models_unavailable",
];

impl EngineError {
    /// This error as it appears in JSON documents: stable code, args, English message.
    pub fn diagnostic(&self) -> Diagnostic {
        Diagnostic {
            code: self.code().into(),
            args: self.args(),
            message: self.to_string(),
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Http(e) => e.code(),
            Self::Workspace(e) => e.code(),
            Self::Import(e) => e.code(),
            Self::Format(e) => e.code(),
            Self::Grpc(e) => e.code(),
            Self::Mcp(e) => e.code(),
            Self::Soap(e) => e.code(),
            Self::Spec(e) => e.code(),
            Self::Protocol(e) => e.code,
            Self::NotFound(_) => "engine.not_found",
            Self::NoWorkspace => "engine.no_workspace",
            Self::BlockingInAsync => "engine.blocking_in_async",
            Self::Runtime(_) => "engine.runtime",
            Self::Internal(_) => "engine.internal",
            Self::PathOutside { .. } => "workspace.path_outside",
            Self::ReadOnly => "workspace.read_only",
            Self::InvalidMove => "engine.invalid_move",
            Self::UndoExpired => "engine.undo_expired",
            Self::NoResponse => "engine.no_response",
            Self::BadRegex { .. } => "engine.bad_regex",
            Self::SettingsParse { .. } => "engine.settings_parse",
            Self::InvalidTab { .. } => "engine.invalid_tab",
            Self::StaleRevision => "settings.stale_revision",
            Self::ShortcutInvalid { .. } => "settings.shortcut_invalid",
            Self::ShortcutConflict { .. } => "settings.shortcut_conflict",
            Self::TransferFailed => "window.transfer_failed",
            Self::TransferExpired => "window.transfer_expired",
            Self::TabNotOwned => "window.tab_not_owned",
            Self::InvalidJson { .. } => "response.invalid_json",
            Self::InvalidFilter { .. } => "response.invalid_filter",
            Self::FilterRuntime { .. } => "response.filter_runtime",
            Self::UnsupportedBody => "response.unsupported_body",
            Self::SnapshotMissing => "response.snapshot_missing",
            Self::DocumentMissing => "response.document_missing",
            Self::JobExists => "response.job_exists",
            Self::TransformTimeout => "transform.timeout",
            Self::ExampleNotFound { .. } => "example.not_found",
            Self::ExampleInvalidName => "example.invalid_name",
            Self::ExampleAssetMissing { .. } => "example.asset_missing",
            Self::InvalidLink => "app.invalid_link",
            Self::ConsoleMissing { .. } => "engine.console_missing",
            Self::ConsoleLimit { .. } => "engine.console_limit",
            Self::PromptRequired(_) => "template.prompt_required",
            Self::Strict { .. } => "template.strict",
            Self::ChainAmbiguous { .. } => "template.chain_ambiguous",
            Self::ChainCycle { .. } => "template.chain_cycle",
            Self::ChainFailed { .. } => "template.chain_failed",
            Self::EnvNotFound(_) => "env.not_found",
            Self::EnvAmbiguous(_) => "env.ambiguous",
            Self::EnvDuplicateName(_) => "env.duplicate_name",
            Self::EnvInvalidName => "env.invalid_name",
            Self::EnvVariableNotFound { .. } => "env.variable_not_found",
            Self::EnvLocalSecret { .. } => "env.local_secret",
            Self::StaleVarsRevision => "vars.stale_revision",
            Self::EnvFileInvalid { .. } => "vars.env_file_invalid",
            Self::Auth(e) => e.code(),
            Self::Secret(e) => e.code(),
            Self::SecretNotSecret { .. } => "secret.not_secret",
            Self::SecretNameTaken { .. } => "secret.name_taken",
            Self::SecretSpanInvalid => "secret.span_invalid",
            Self::OAuth2LoginRequired => "auth.oauth2_login_required",
            Self::OAuth2TokenFailed { .. } => "auth.oauth2_token_failed",
            Self::OAuth2Timeout => "auth.oauth2_timeout",
            Self::OAuth2CallbackUnsupported => "auth.oauth2_callback_unsupported",
            Self::OAuth2Denied => "auth.oauth2_denied",
            Self::OAuth2Expired => "auth.oauth2_expired",
            Self::FlowUnknown => "auth.flow_unknown",
            Self::CookiesStaleRevision => "cookies.stale_revision",
            Self::CookiesInvalidFile { .. } => "cookies.invalid_file",
            Self::ImportTooLarge { .. } => "import.too_large",
            Self::ImportUnreadable { .. } => "import.unreadable",
            Self::ImportPreviewExpired => "import.preview_expired",
            Self::ImportTooManyFiles { .. } => "import.too_many_files",
            Self::ImportBatchTooLarge { .. } => "import.batch_too_large",
            Self::ImportNoSources => "import.no_sources",
            Self::ImportNothingSelected => "import.nothing_selected",
            Self::ImportUnknownItem { .. } => "import.unknown_item",
            Self::ExportNotARequest => "export.not_a_request",
            Self::ExportNotAContainer => "export.not_a_container",
            Self::ExportNotAnItem { .. } => "export.not_an_item",
            Self::ExportWrite { .. } => "export.write",
            Self::WorkspaceInUse { .. } => "workspace.in_use",
            Self::WorkspaceMoveTargetExists { .. } => "workspace.move_target_exists",
            Self::WorkspaceInvalidName => "workspace.invalid_name",
            Self::WorkspaceTrashUnavailable { .. } => "workspace.trash_unavailable",
            Self::WorkspaceNotRecent { .. } => "workspace.not_recent",
            Self::HistoryUnavailable { .. } => "history.unavailable",
            Self::HistoryTooNew { .. } => "history.too_new",
            Self::HistoryIo(_) => "history.io",
            Self::HistoryNotFound { .. } => "history.not_found",
            Self::HistoryParentMissing { .. } => "history.parent_missing",
            Self::ResponseHistoryMissing { .. } => "response.history_missing",
            Self::InvalidHistoryLimit { .. } => "settings.invalid_history_limit",
            Self::InvalidDataDir { .. } => "settings.invalid_data_dir",
            Self::DataDirUnsaved { .. } => "settings.data_dir_unsaved",
            Self::TrustRequired { .. } => "workspace.trust_required",
            Self::Script { error, .. } => error.code,
            Self::RunDataUnsupported { .. } => "run.data_unsupported",
            Self::RunDataIo { .. } => "run.data_io",
            Self::RunDataInvalid { .. } => "run.data_invalid",
            Self::RunDataEmpty { .. } => "run.data_empty",
            Self::RunFolderNotFound { .. } => "run.folder_not_found",
            Self::RunRequestNotInTarget { .. } => "run.request_not_in_target",
            Self::RunNotATarget { .. } => "run.not_a_target",
            Self::RunIterationsInvalid { .. } => "run.iterations_invalid",
            Self::RunBusy => "run.busy",
            Self::RunNoReport => "run.no_report",
            Self::RunReportWrite { .. } => "run.report_write",
            Self::LoadInvalid { .. } => "load.invalid",
            Self::LoadCapExceeded { .. } => "load.cap_exceeded",
            Self::LoadDurationInvalid { .. } => "load.duration_invalid",
            Self::LoadThresholdInvalid { .. } => "load.threshold_invalid",
            Self::ReportUnsupported { .. } => "report.unsupported",
            Self::LoadBusy => "load.busy",
            Self::LoadNoReport => "load.no_report",
            Self::ScheduleInvalid { .. } => "monitor.schedule_invalid",
            Self::MonitorFailed { .. } => "monitor.failed",
            Self::SavedNameRequired => "saved.name_required",
            Self::SavedNotFound { .. } => "saved.not_found",
            Self::RunHistoryNotFound { .. } => "run_history.not_found",
            Self::GraphqlVariablesInvalid { .. } => "graphql.variables_invalid",
            Self::GraphqlIntrospectionFailed { .. } => "graphql.introspection_failed",
            Self::GraphqlSchemaTooLarge { .. } => "graphql.schema_too_large",
            Self::WsJsonInvalid { .. } => "ws.json_invalid",
            Self::WsBinaryInvalid => "ws.binary_invalid",
            Self::WsMessageTooLarge { .. } => "ws.message_too_large",
            Self::SseBadResponse { .. } => "sse.bad_response",
            Self::SseEventTooLarge { .. } => "sse.event_too_large",
            Self::SessionBusy => "session.busy",
            Self::SessionNotOpen => "session.not_open",
            Self::SessionReceiveOnly => "session.receive_only",
            Self::SessionCloseCodeInvalid { .. } => "session.close_code_invalid",
            Self::SessionMessageNotFound { .. } => "session.message_not_found",
            Self::SendKindUnsupported { .. } | Self::SendSubscriptionUnsupported => {
                "send.kind_unsupported"
            }
            Self::ExportKindUnsupported { .. } => "export.kind_unsupported",
            Self::GraphqlOperationNotFound { .. } => "graphql.operation_not_found",
            Self::GraphqlInitPayloadInvalid { .. } => "graphql.init_payload_invalid",
            Self::GraphqlAckTimeout { .. } => "graphql.ack_timeout",
            Self::GraphqlSubscriptionRejected { .. } => "graphql.subscription_rejected",
            Self::GraphqlSubscriptionError { .. } => "graphql.subscription_error",
            Self::SioHandshakeFailed { .. } => "sio.handshake_failed",
            Self::SioOpenInvalid => "sio.open_invalid",
            Self::SioConnectError { .. } => "sio.connect_error",
            Self::SioConnectTimeout { .. } => "sio.connect_timeout",
            Self::SioPingTimeout { .. } => "sio.ping_timeout",
            Self::SioPacketInvalid { .. } => "sio.packet_invalid",
            Self::SioEmitInvalid { .. } => "sio.emit_invalid",
            Self::SioPayloadTooLarge { .. } => "sio.payload_too_large",
            Self::SioAuthInvalid { .. } => "sio.auth_invalid",
            Self::SessionCmdUnsupported { .. } => "session.cmd_unsupported",
            Self::SoapWsdlFetchFailed { .. } => "soap.wsdl_fetch_failed",
            Self::SoapWsdlMissing => "soap.wsdl_missing",
            Self::SpecSyncExpired => "spec.sync_expired",
            Self::SpecSyncStale => "spec.sync_stale",
            Self::MockPortInUse { .. } => "mock.port_in_use",
            Self::MockBindFailed { .. } => "mock.bind_failed",
            Self::MockNotFound { .. } => "mock.not_found",
            Self::MockAlreadyRunning { .. } => "mock.already_running",
            Self::MockInvalidKnobs { .. } => "mock.invalid_knobs",
            Self::GitNotInstalled => "git.not_installed",
            Self::GitNotARepo => "git.not_a_repo",
            Self::GitCommandFailed { .. } => "git.command_failed",
            Self::GitAuthFailed { .. } => "git.auth_failed",
            Self::GitNoUpstream { .. } => "git.no_upstream",
            Self::GitNothingToCommit => "git.nothing_to_commit",
            Self::GitEmptyMessage => "git.empty_message",
            Self::GitIdentityMissing => "git.identity_missing",
            Self::GitCancelled => "git.cancelled",
            Self::GitReadFailed { .. } => "git.read_failed",
            Self::GitNotConflicted { .. } => "git.not_conflicted",
            Self::GitResolveIncomplete { .. } => "git.resolve_incomplete",
            Self::ColorThemeSyntax { .. } => "color_theme.syntax",
            Self::ColorThemeSchemaUnsupported { .. } => "color_theme.schema_unsupported",
            Self::ColorThemeNameMissing => "color_theme.name_missing",
            Self::ColorThemeNoVariant => "color_theme.no_variant",
            Self::ColorThemeTooLarge { .. } => "color_theme.too_large",
            Self::ColorThemeNotFound { .. } => "color_theme.not_found",
            Self::ColorThemeBuiltinReadonly { .. } => "color_theme.builtin_readonly",
            Self::ColorThemeNoStore => "color_theme.no_store",
            Self::TemplateNotRequest { .. } => "request_template.not_request",
            Self::TemplateNoHeaders { .. } => "request_template.no_headers",
            Self::PluginManifestMissing { .. } => "plugin.manifest_missing",
            Self::PluginManifestInvalid { .. } => "plugin.manifest_invalid",
            Self::PluginAbiUnsupported { .. } => "plugin.abi_unsupported",
            Self::PluginExportMissing { .. } => "plugin.export_missing",
            Self::PluginImportUnknown { .. } => "plugin.import_unknown",
            Self::PluginInvalidModule { .. } => "plugin.invalid_module",
            Self::PluginPathUnsafe { .. } => "plugin.path_unsafe",
            Self::PluginTooLarge { .. } => "plugin.too_large",
            Self::PluginExists { .. } => "plugin.exists",
            Self::PluginNoStore => "plugin.no_store",
            Self::PluginPrefixTaken { .. } => "plugin.prefix_taken",
            Self::PluginFunctionTaken { .. } => "plugin.function_taken",
            Self::PluginNotInstalled { .. } => "plugin.not_installed",
            Self::PluginDisabled { .. } => "plugin.disabled",
            Self::PluginApprovalRequired { .. } => "plugin.approval_required",
            Self::PluginAuthTypeMissing { .. } => "plugin.auth_type_missing",
            Self::PluginFailed { .. } => "plugin.failed",
            Self::PluginAbi { .. } => "plugin.abi",
            Self::PluginTimeout { .. } => "plugin.timeout",
            Self::PluginMemory { .. } => "plugin.memory",
            Self::PluginCancelled { .. } => "plugin.cancelled",
            Self::PluginTrap { .. } => "plugin.trap",
            Self::PluginNetworkLimit { .. } => "plugin.network_limit",
            Self::AiDisabled => "ai.disabled",
            Self::AiKeyMissing { .. } => "ai.key_missing",
            Self::AiModelMissing { .. } => "ai.model_missing",
            Self::AiQuestionEmpty => "ai.question_empty",
            Self::AiEndpointMissing { .. } => "ai.endpoint_missing",
            Self::AiHeaderInvalid { .. } => "ai.header_invalid",
            Self::AiTimeoutInvalid { .. } => "ai.timeout_invalid",
            Self::AiEndpointInvalid { .. } => "ai.endpoint_invalid",
            Self::AiEndpointInsecure { .. } => "ai.endpoint_insecure",
            Self::AiKeyInvalid => "ai.key_invalid",
            Self::AiModelNotFound { .. } => "ai.model_not_found",
            Self::AiRateLimited { .. } => "ai.rate_limited",
            Self::AiProviderError { .. } => "ai.provider_error",
            Self::AiUnreachable { .. } => "ai.unreachable",
            Self::AiTimeout { .. } => "ai.timeout",
            Self::AiPreviewExpired => "ai.preview_expired",
            Self::AiBusy => "ai.busy",
            Self::AiInvalidOutput { .. } => "ai.invalid_output",
            Self::AiModelsUnavailable { .. } => "ai.models_unavailable",
            Self::AiToolsUnavailable => "ai.tools_unavailable",
            Self::AiToolsUnsupported { .. } => "ai.tools_unsupported",
            Self::AiAgentRoundLimit { .. } => "ai.agent_round_limit",
            Self::AiConversationTooLong { .. } => "ai.conversation_too_long",
            Self::AiConversationMissing => "ai.conversation_missing",
            Self::AiToolArgsTooLong { .. } => "ai.tool_args_too_long",
            Self::AiToolCallsLimit { .. } => "ai.tool_calls_limit",
            Self::McpServerPortInUse { .. } => "mcp_server.port_in_use",
            Self::McpServerBindFailed { .. } => "mcp_server.bind_failed",
            Self::McpServerPortInvalid { .. } => "mcp_server.port_invalid",
            Self::McpServerTokenUnavailable => "mcp_server.token_unavailable",
            Self::McpServerTokenRejected => "mcp_server.token_rejected",
            Self::McpServerAppUnreachable { .. } => "mcp_server.app_unreachable",
            Self::McpServerPermissionDenied { .. } => "mcp_server.permission_denied",
            Self::McpServerPermissionTimeout { .. } => "mcp_server.permission_timeout",
            Self::McpServerPermissionUnavailable => "mcp_server.permission_unavailable",
            Self::McpServerBusy => "mcp_server.busy",
            Self::McpServerKindUnsupported { .. } => "mcp_server.kind_unsupported",
            Self::McpServerNotFound { .. } => "mcp_server.not_found",
            Self::McpServerInvalidArguments { .. } => "mcp_server.invalid_arguments",
            Self::UpdateCheckFailed { .. } => "update.check_failed",
            Self::UpdateNotPending => "update.not_pending",
            Self::UpdateInstallFailed { .. } => "update.install_failed",
            Self::UpdateSignatureInvalid => "update.signature_invalid",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::Http(e) => return e.args(),
            Self::Workspace(e) => return e.args(),
            Self::Import(e) => return e.args(),
            Self::Format(e) => return e.args(),
            Self::Grpc(e) => return e.args(),
            Self::Mcp(e) => return e.args(),
            Self::Soap(e) => return e.args(),
            Self::Spec(e) => return e.args(),
            Self::Protocol(e) => e.args.clone(),
            Self::NotFound(id) | Self::MockNotFound { id } | Self::MockAlreadyRunning { id } => {
                vec![("id", id.to_string())]
            }
            Self::MockPortInUse { port } => vec![("port", port.to_string())],
            Self::MockBindFailed { port, message } => {
                vec![("port", port.to_string()), ("message", message.clone())]
            }
            Self::MockInvalidKnobs { field } => vec![("field", (*field).to_owned())],
            Self::GitCommandFailed { step, message } => {
                vec![("step", step.clone()), ("message", message.clone())]
            }
            Self::GitAuthFailed { message } | Self::GitReadFailed { message } => {
                vec![("message", message.clone())]
            }
            Self::GitNoUpstream { branch } => vec![("branch", branch.clone())],
            Self::GitNotConflicted { path } => vec![("path", path.clone())],
            Self::GitResolveIncomplete { missing } => vec![("missing", missing.to_string())],
            Self::ColorThemeSyntax { line, column } => {
                vec![("line", line.to_string()), ("column", column.to_string())]
            }
            Self::ColorThemeSchemaUnsupported { schema } => vec![("schema", schema.clone())],
            Self::ColorThemeTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
            Self::ColorThemeNotFound { id } | Self::ColorThemeBuiltinReadonly { id } => {
                vec![("id", id.clone())]
            }
            Self::TemplateNotRequest { path } | Self::TemplateNoHeaders { path } => {
                vec![("path", path.clone())]
            }
            Self::PluginManifestMissing { file } => vec![("file", file.clone())],
            Self::PluginManifestInvalid { file, reason } => {
                vec![("file", file.clone()), ("reason", reason.clone())]
            }
            Self::PluginAbiUnsupported { abi } => vec![("abi", abi.to_string())],
            Self::PluginExportMissing { export } => vec![("export", export.clone())],
            Self::PluginImportUnknown { import } => vec![("import", import.clone())],
            Self::PluginInvalidModule { reason } => vec![("reason", reason.clone())],
            Self::PluginPathUnsafe { path } => vec![("path", path.clone())],
            Self::PluginTooLarge { file, bytes, max } => vec![
                ("file", file.clone()),
                ("bytes", bytes.to_string()),
                ("max", max.to_string()),
            ],
            Self::PluginExists { plugin }
            | Self::PluginNotInstalled { plugin }
            | Self::PluginDisabled { plugin }
            | Self::PluginApprovalRequired { plugin }
            | Self::PluginCancelled { plugin } => vec![("plugin", plugin.clone())],
            Self::PluginPrefixTaken { prefix, plugin } => {
                vec![("prefix", prefix.clone()), ("plugin", plugin.clone())]
            }
            Self::PluginFunctionTaken { name, plugin } => {
                vec![("name", name.clone()), ("plugin", plugin.clone())]
            }
            Self::PluginAuthTypeMissing { plugin, auth_type } => {
                vec![("plugin", plugin.clone()), ("auth_type", auth_type.clone())]
            }
            Self::PluginFailed { plugin, message } => {
                vec![("plugin", plugin.clone()), ("message", message.clone())]
            }
            Self::PluginAbi { plugin, reason } | Self::PluginTrap { plugin, reason } => {
                vec![("plugin", plugin.clone()), ("reason", reason.clone())]
            }
            Self::PluginTimeout { plugin, ms } => {
                vec![("plugin", plugin.clone()), ("ms", ms.to_string())]
            }
            Self::PluginMemory { plugin, max } | Self::PluginNetworkLimit { plugin, max } => {
                vec![("plugin", plugin.clone()), ("max", max.to_string())]
            }
            Self::AiKeyMissing { provider }
            | Self::AiModelMissing { provider }
            | Self::AiEndpointMissing { provider } => vec![("provider", provider.clone())],
            Self::AiHeaderInvalid { name } => vec![("name", name.clone())],
            Self::AiTimeoutInvalid { secs } => vec![("secs", secs.clone())],
            Self::AiEndpointInvalid { url } | Self::AiEndpointInsecure { url } => {
                vec![("url", url.clone())]
            }
            Self::AiModelNotFound { model } | Self::AiToolsUnsupported { model } => {
                vec![("model", model.clone())]
            }
            Self::AiAgentRoundLimit { max } => vec![("max", max.to_string())],
            Self::AiToolCallsLimit { max } => vec![("max", max.to_string())],
            Self::AiConversationTooLong { limit } | Self::AiToolArgsTooLong { limit } => {
                vec![("limit", limit.to_string())]
            }
            Self::AiRateLimited { retry_after } => vec![("retry_after", retry_after.clone())],
            Self::AiProviderError { status, message } => {
                vec![("status", status.clone()), ("message", message.clone())]
            }
            Self::AiUnreachable { endpoint, cause } => {
                vec![("endpoint", endpoint.clone()), ("cause", cause.clone())]
            }
            Self::AiTimeout { phase, secs } => {
                vec![("phase", phase.clone()), ("secs", secs.clone())]
            }
            Self::AiInvalidOutput { kind, reason } => {
                vec![("kind", kind.clone()), ("reason", reason.clone())]
            }
            Self::AiModelsUnavailable { provider, cause } => {
                vec![("provider", provider.clone()), ("cause", cause.clone())]
            }
            Self::McpServerPortInUse { port }
            | Self::McpServerPortInvalid { port }
            | Self::McpServerAppUnreachable { port } => vec![("port", port.to_string())],
            Self::McpServerBindFailed { port, reason } => {
                vec![("port", port.to_string()), ("reason", reason.clone())]
            }
            Self::McpServerPermissionDenied { request } => vec![("request", request.clone())],
            Self::McpServerPermissionTimeout { request, seconds } => {
                vec![
                    ("request", request.clone()),
                    ("seconds", seconds.to_string()),
                ]
            }
            Self::McpServerKindUnsupported { kind } => vec![("kind", kind.clone())],
            Self::McpServerNotFound { id } => vec![("id", id.clone())],
            Self::McpServerInvalidArguments { detail } => vec![("detail", detail.clone())],
            Self::UpdateCheckFailed { reason } | Self::UpdateInstallFailed { reason } => {
                vec![("reason", reason.clone())]
            }
            Self::Runtime(e) => vec![("message", e.to_string())],
            Self::Internal(message) => vec![("message", message.clone())],
            Self::PathOutside { path } => vec![("path", path.display().to_string())],
            Self::BadRegex { reason } => vec![("reason", reason.clone())],
            Self::SettingsParse { path, line, column } => vec![
                ("path", path.display().to_string()),
                ("line", line.to_string()),
                ("column", column.to_string()),
            ],
            Self::InvalidTab { tab } => vec![("tab", tab.clone())],
            Self::ShortcutInvalid { command } => vec![("command", command.clone())],
            Self::ShortcutConflict { command, other } => {
                vec![("command", command.clone()), ("other", other.clone())]
            }
            Self::InvalidJson { line, column }
            | Self::GraphqlVariablesInvalid { line, column }
            | Self::GraphqlInitPayloadInvalid { line, column }
            | Self::SioAuthInvalid { line, column }
            | Self::WsJsonInvalid { line, column } => {
                vec![("line", line.to_string()), ("column", column.to_string())]
            }
            Self::GraphqlOperationNotFound { name } => vec![("name", name.clone())],
            Self::GraphqlAckTimeout { ms }
            | Self::SioConnectTimeout { ms }
            | Self::SioPingTimeout { ms } => vec![("ms", ms.to_string())],
            Self::GraphqlSubscriptionRejected { code, reason } => {
                vec![("code", code.to_string()), ("reason", reason.clone())]
            }
            Self::SoapWsdlFetchFailed { location, status } => {
                vec![
                    ("location", location.clone()),
                    ("status", status.to_string()),
                ]
            }
            Self::GraphqlSubscriptionError { message } | Self::SioConnectError { message } => {
                vec![("message", message.clone())]
            }
            Self::SioHandshakeFailed { status } => vec![("status", status.to_string())],
            Self::SioPacketInvalid { preview } => {
                vec![("preview", preview.clone())]
            }
            Self::SioEmitInvalid { reason } => vec![("reason", (*reason).to_owned())],
            Self::SioPayloadTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
            Self::SessionCmdUnsupported { cmd } => vec![("cmd", (*cmd).to_owned())],
            Self::GraphqlIntrospectionFailed { status, message } => {
                vec![("status", status.to_string()), ("message", message.clone())]
            }
            Self::GraphqlSchemaTooLarge { bytes, max }
            | Self::WsMessageTooLarge { bytes, max }
            | Self::SseEventTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
            Self::SseBadResponse {
                status,
                content_type,
            } => vec![
                ("status", status.to_string()),
                ("content_type", content_type.clone()),
            ],
            Self::SessionCloseCodeInvalid { code } => vec![("code", code.to_string())],
            Self::SessionMessageNotFound { seq } => vec![("seq", seq.to_string())],
            Self::SendKindUnsupported { kind } | Self::ExportKindUnsupported { kind } => {
                vec![("kind", kind_name(*kind).to_owned())]
            }
            Self::SendSubscriptionUnsupported => vec![("kind", SUBSCRIPTION_KIND.to_owned())],
            Self::InvalidFilter { language, reason } => vec![
                ("language", language_name(*language).to_owned()),
                ("reason", reason.clone()),
            ],
            Self::FilterRuntime { reason } => vec![("reason", reason.clone())],
            Self::ExampleNotFound { id } | Self::ConsoleMissing { id } => {
                vec![("id", id.to_string())]
            }
            Self::ExampleAssetMissing { path }
            | Self::WorkspaceInUse { path }
            | Self::WorkspaceMoveTargetExists { path }
            | Self::WorkspaceNotRecent { path } => {
                vec![("path", path.display().to_string())]
            }
            // `target` picks the message of the error over that of the warning.
            Self::WorkspaceTrashUnavailable { path } => vec![
                ("path", path.display().to_string()),
                ("target", "workspace".to_owned()),
            ],
            Self::ConsoleLimit { limit } => vec![("limit", limit.to_string())],
            Self::PromptRequired(fields) => {
                let keys: Vec<&str> = fields.iter().map(|f| f.key.as_str()).collect();
                let defaults = fields
                    .iter()
                    .map(|f| (format!("default:{}", f.key), f.default.clone()));
                return std::iter::once(("keys".to_owned(), keys.join("\n")))
                    .chain(defaults)
                    .collect();
            }
            Self::Strict { warnings } => vec![("count", warnings.len().to_string())],
            Self::ChainAmbiguous { reference } => vec![("ref", reference.clone())],
            Self::ChainCycle { path } => vec![("path", path.clone())],
            Self::ChainFailed { reference, code } => {
                vec![("ref", reference.clone()), ("code", code.clone())]
            }
            Self::EnvNotFound(name) | Self::EnvAmbiguous(name) | Self::EnvDuplicateName(name) => {
                vec![("name", name.clone())]
            }
            Self::Auth(e) => e.args(),
            Self::SecretNotSecret { key } => vec![("key", key.clone())],
            Self::SecretNameTaken { name }
            | Self::EnvVariableNotFound { name }
            | Self::EnvLocalSecret { name } => vec![("name", name.clone())],
            Self::OAuth2TokenFailed { status, error } => {
                vec![("status", status.to_string()), ("error", error.clone())]
            }
            Self::Secret(SecretError::Backend(message)) => vec![("message", message.clone())],
            Self::CookiesInvalidFile { reason } | Self::HistoryUnavailable { reason } => {
                vec![("reason", reason.clone())]
            }
            Self::HistoryTooNew { found, known } => {
                vec![("found", found.to_string()), ("known", known.to_string())]
            }
            Self::HistoryNotFound { id }
            | Self::HistoryParentMissing { id }
            | Self::ResponseHistoryMissing { id } => vec![("id", id.to_string())],
            Self::InvalidHistoryLimit { field, min, max } => vec![
                ("field", field.clone()),
                ("min", min.to_string()),
                ("max", max.to_string()),
            ],
            Self::InvalidDataDir { path, reason } => {
                vec![("path", path.clone()), ("reason", reason.clone())]
            }
            Self::DataDirUnsaved { count } => vec![("count", count.to_string())],
            Self::TrustRequired {
                census,
                origin,
                name,
            } => vec![
                ("total", census.total.to_string()),
                ("collection", census.collection.to_string()),
                ("folders", census.folders.to_string()),
                ("requests", census.requests.to_string()),
                ("commands", census.commands.to_string()),
                (
                    "origin",
                    match origin {
                        TrustOrigin::Git => "git",
                        TrustOrigin::Folder => "folder",
                    }
                    .to_owned(),
                ),
                ("name", name.clone()),
            ],
            Self::Script {
                error,
                phase,
                limits,
            } => crate::scripts::error_args(error, *phase, limits),
            Self::ImportTooLarge { limit } => vec![("limit", limit.to_string())],
            Self::ImportTooManyFiles { limit } => vec![("limit", limit.to_string())],
            Self::ImportBatchTooLarge { limit } => vec![("limit", limit.to_string())],
            Self::ImportUnknownItem { key } => vec![("key", key.clone())],
            Self::ImportUnreadable { path }
            | Self::ExportNotAnItem { path }
            | Self::ExportWrite { path } => vec![("path", path.clone())],
            Self::RunDataUnsupported { path, extension } => {
                vec![("path", path.clone()), ("extension", extension.clone())]
            }
            Self::RunDataIo { path, message } | Self::RunReportWrite { path, message } => {
                vec![("path", path.clone()), ("message", message.clone())]
            }
            Self::RunDataInvalid {
                path,
                line,
                column,
                message,
            } => {
                let mut pairs = vec![("path", path.clone()), ("line", line.to_string())];
                if let Some(column) = column {
                    pairs.push(("column", column.to_string()));
                }
                pairs.push(("message", message.clone()));
                pairs
            }
            Self::RunDataEmpty { path } | Self::RunNotATarget { path } => {
                vec![("path", path.clone())]
            }
            Self::RunFolderNotFound { name } => vec![("name", name.clone())],
            Self::RunRequestNotInTarget { id } => vec![("id", id.to_string())],
            Self::RunIterationsInvalid { value } => vec![("value", value.to_string())],
            Self::LoadInvalid { field } => vec![("field", field.clone())],
            Self::LoadCapExceeded { field, max } => {
                vec![("field", field.clone()), ("max", max.clone())]
            }
            Self::LoadDurationInvalid { value } | Self::LoadThresholdInvalid { value } => {
                vec![("value", value.clone())]
            }
            Self::ReportUnsupported { kind } => vec![("kind", kind.clone())],
            Self::ScheduleInvalid { value } => vec![("value", value.clone())],
            Self::MonitorFailed {
                target,
                environment,
                cause,
                streak,
            } => vec![
                ("target", target.clone()),
                ("environment", environment.clone()),
                ("cause", cause.clone()),
                ("streak", streak.clone()),
            ],
            Self::SavedNotFound { id } | Self::RunHistoryNotFound { id } => {
                vec![("id", id.clone())]
            }
            Self::EnvFileInvalid { path, line } => {
                let mut pairs = vec![("path", path.clone())];
                if let Some(line) = line {
                    pairs.push(("line", line.to_string()));
                }
                pairs
            }
            Self::NoWorkspace
            | Self::BlockingInAsync
            | Self::RunBusy
            | Self::RunNoReport
            | Self::LoadBusy
            | Self::LoadNoReport
            | Self::SavedNameRequired
            | Self::ReadOnly
            | Self::InvalidMove
            | Self::UndoExpired
            | Self::NoResponse
            | Self::StaleRevision
            | Self::TransferFailed
            | Self::TransferExpired
            | Self::TabNotOwned
            | Self::UnsupportedBody
            | Self::SnapshotMissing
            | Self::DocumentMissing
            | Self::JobExists
            | Self::TransformTimeout
            | Self::ExampleInvalidName
            | Self::InvalidLink
            | Self::EnvInvalidName
            | Self::StaleVarsRevision
            | Self::Secret(_)
            | Self::SecretSpanInvalid
            | Self::OAuth2LoginRequired
            | Self::OAuth2Timeout
            | Self::OAuth2CallbackUnsupported
            | Self::OAuth2Denied
            | Self::OAuth2Expired
            | Self::FlowUnknown
            | Self::CookiesStaleRevision
            | Self::ImportPreviewExpired
            | Self::ImportNoSources
            | Self::ImportNothingSelected
            | Self::ExportNotARequest
            | Self::ExportNotAContainer
            | Self::WorkspaceInvalidName
            | Self::WsBinaryInvalid
            | Self::SessionBusy
            | Self::SessionNotOpen
            | Self::SessionReceiveOnly
            | Self::SioOpenInvalid
            | Self::SoapWsdlMissing
            | Self::SpecSyncExpired
            | Self::SpecSyncStale
            | Self::GitNotInstalled
            | Self::GitNotARepo
            | Self::GitNothingToCommit
            | Self::GitEmptyMessage
            | Self::GitIdentityMissing
            | Self::GitCancelled
            | Self::ColorThemeNameMissing
            | Self::ColorThemeNoVariant
            | Self::ColorThemeNoStore
            | Self::PluginNoStore
            | Self::AiDisabled
            | Self::AiQuestionEmpty
            | Self::AiKeyInvalid
            | Self::AiPreviewExpired
            | Self::AiBusy
            | Self::AiToolsUnavailable
            | Self::AiConversationMissing
            | Self::McpServerTokenUnavailable
            | Self::McpServerTokenRejected
            | Self::McpServerPermissionUnavailable
            | Self::McpServerBusy
            | Self::UpdateNotPending
            | Self::UpdateSignatureInvalid
            | Self::HistoryIo(_) => vec![],
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}

impl From<sendrook_git::GitError> for EngineError {
    fn from(e: sendrook_git::GitError) -> Self {
        use sendrook_git::GitError as G;
        match e {
            G::NotInstalled => Self::GitNotInstalled,
            G::NotARepo => Self::GitNotARepo,
            G::CommandFailed { step, message } => Self::GitCommandFailed {
                step: step.to_owned(),
                message,
            },
            G::AuthFailed { message } => Self::GitAuthFailed { message },
            G::NoUpstream { branch } => Self::GitNoUpstream { branch },
            G::NothingToCommit => Self::GitNothingToCommit,
            G::IdentityMissing => Self::GitIdentityMissing,
            G::Cancelled => Self::GitCancelled,
            G::Read { message } => Self::GitReadFailed { message },
        }
    }
}

impl From<sendrook_storage::data_dir::DataDirError> for EngineError {
    fn from(e: sendrook_storage::data_dir::DataDirError) -> Self {
        use sendrook_storage::data_dir::DataDirError as D;
        match e {
            D::Invalid { path, reason } => Self::InvalidDataDir { path, reason },
        }
    }
}

impl From<sendrook_storage::StoreError> for EngineError {
    fn from(e: sendrook_storage::StoreError) -> Self {
        use sendrook_storage::StoreError as S;
        match e {
            S::Unavailable { reason } => Self::HistoryUnavailable { reason },
            S::TooNew { found, known } => Self::HistoryTooNew { found, known },
            e @ (S::Sqlite(_) | S::Encode(_) | S::Path { .. }) => Self::HistoryIo(e.to_string()),
        }
    }
}
