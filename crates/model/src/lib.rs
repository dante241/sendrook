//! Sendrook data model (pure, no IO).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod ai;
mod assertions;
mod auth;
mod color_theme;
mod console;
mod desktop;
mod diagnostic;
mod docs;
mod edit;
mod example;
mod explain;
mod git;
mod history;
mod interop;
mod load;
mod mock;
mod monitor;
mod network;
mod plugin;
mod protocol;
mod resolved;
mod response;
mod response_tools;
mod run;
mod scripts;
mod settings;
mod spec;
mod templates;
mod tree;
mod user;
mod vars;
mod view;
mod workspaces;
mod yaml;

pub mod bulk;
pub mod cookie;
pub mod url;

pub use ai::{
    AiArtifact, AiArtifactKind, AiAsk, AiAuthScheme, AiConnection, AiEndpoint, AiEvent, AiGateway,
    AiModels, AiPreview, AiProvider, AiResult, AiSegment, AiSettings,
};
pub use assertions::{AssertOp, AssertTarget, Assertion};
pub use auth::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, DigestAlgorithm,
    DigestAuth, InheritedAuth, JwtAlgorithm, JwtAuth, OAuth1Auth, OAuth1Method, OAuth1Placement,
    OAuth2Auth, OAuth2ClientAuth, OAuth2Flow, OAuth2Grant, SecretScope, TokenInfo, WireAuth,
};
pub use color_theme::{
    ActiveTheme, THEME_SCHEMA, ThemeCatalog, ThemeDef, ThemeFonts, ThemeInfo, ThemePreview,
    ThemeRemoved, ThemeSource, ThemeSwatch, ThemeVariant, effective_mode,
};
pub use console::{
    ConsoleChanged, ConsoleEntry, ConsoleFilter, ConsoleLevel, ConsoleOutcome, ConsolePreview,
    ConsoleResponse, ConsoleScriptLog, ConsoleSnapshot, ConsoleSummary,
};
pub use desktop::{
    Pane, SettingsSnapshot, TabDetached, TabTransfer, WindowBootstrap, WindowLocalState,
    WindowReceipt, WindowTab, WindowTarget,
};
pub use diagnostic::Diagnostic;
pub use docs::{DescriptionView, DocsEntry, DocsExample, DocsPage};
pub use edit::RequestEdit;
pub use example::{Example, ExampleBody, ExampleResponse, ExampleSaved, ExampleSummary};
pub use explain::{SettingsExplain, SettingsLevel, SettingsSources, explain};
pub use git::{
    GIT_LOG_LIMIT, GitBranch, GitCommit, GitConflict, GitConflictField, GitDiff, GitFile,
    GitFileState, GitItemMark, GitMark, GitMerge, GitRepo, GitResolution, GitSide, GitStatus,
    GitSyncKind,
};
pub use history::{
    DataDirMoved, DataDirNotice, HistoryBody, HistoryChanged, HistoryClearScope, HistoryCursor,
    HistoryEntry, HistoryLimitError, HistoryOpened, HistoryOutcome, HistoryPage, HistoryPart,
    HistoryQuery, HistoryResponse, HistorySettings, HistoryStats, HistorySummary, PendingDataDir,
    SavedAs,
};
pub use interop::{
    ExportFormat, ExportSaved, Exported, ImportBatch, ImportFormat, ImportItem, ImportItemKind,
    ImportReport, ImportSource, Snippet, SnippetLang,
};
pub use load::{
    AxisTick, ChartAxis, ErrorCount, LoadBucket, LoadConfig, LoadEvent, LoadOptions, LoadPlan,
    LoadProgress, LoadReport, LoadSpec, LoadTargetRequest, LoadTestOpen, LoadTestSection,
    LoadThresholdKind, LoadThresholds, LoadTotals, ReportFile, SavedLoadTest, ThresholdResult,
};
pub use mock::{
    MOCK_DEFAULT_PORT, MOCK_EXAMPLE_LIMIT, MOCK_LATENCY_MAX_MS, MOCK_TRAFFIC_LIMIT, MockDef,
    MockEvent, MockHit, MockHitSource, MockInfo, MockKnobs, MockSource, SavedMock,
};
pub use monitor::{
    Monitor, MonitorFailed, MonitorRan, MonitorStatus, RunKind, RunQuery, RunRecord,
    RunRecordOutcome, RunRecordReport, RunRecordSummary, RunSource, Schedule,
};
pub use network::{CookieRow, CookieSnapshot, HostClientCert, NetworkSettings, ProxyMode};
pub use plugin::{
    InstalledPlugin, NetworkPermission, PLUGIN_ABI, PLUGIN_SCHEMA, PluginAuth, PluginAuthType,
    PluginAuthTypeInfo, PluginCatalog, PluginField, PluginGrants, PluginImporter, PluginInfo,
    PluginLimitsInfo, PluginManifest, PluginPermissions, PluginPreview, PluginProvides, PluginRef,
    PluginRemoved, PluginReplaces, PluginStatus, SecretsPermission, VariablesPermission,
};
pub use protocol::{
    CloseBy, GraphqlSchemaInfo, GraphqlWsProtocol, GraphqlWsSpec, GrpcMethodInfo, GrpcMethodKind,
    GrpcServiceInfo, GrpcServices, GrpcSource, GrpcSpec, GrpcStatus, McpCall, McpCallKind,
    McpCallResult, McpEntry, McpEra, McpServerInfo, McpSpec, McpTransport, MessageBody, MessageDir,
    MessageFormat, MessageKind, MqttPublish, MqttSpec, MqttSubscribe, MqttSubscription,
    MqttVersion, MqttWill, OutgoingMessage, RealtimeSpec, RequestKind, RpcInfo,
    SOAP11_EMPTY_ENVELOPE, SavedEmit, SavedMessage, SavedPublish, SessionCmd, SessionEvent,
    SessionHandshake, SessionMessage, SioEmit, SoapOperationInfo, SoapPortInfo, SoapServiceInfo,
    SoapServices, SoapSpec, SoapStyle, SoapVersion, SocketioSpec,
};
pub use resolved::{
    ResolvedBody, ResolvedHeader, ResolvedPart, ResolvedPartValue, ResolvedRequest,
};
pub use response::{
    CertInfo, HttpVersion, Redirect, Response, ResponseBody, SentHeader, SentRequest, Size, Timing,
    TlsInfo,
};
pub use response_tools::{
    DiffKind, DiffPage, DiffPart, DiffRow, FilterLanguage, FilterSpec, ResponseRef, ResponseSource,
    TransformView,
};
pub use run::{
    IterationInfo, ReportKind, RunData, RunDataPreview, RunEvent, RunHeader, RunItem, RunIteration,
    RunOptions, RunOutcome, RunPlan, RunPlanItem, RunProgress, RunReport, RunStartOptions,
    RunTarget, RunTargetInfo, RunTargetKind, RunTotals,
};
pub use scripts::{
    ScriptCensus, Scripts, TestResult, TestSource, TrustDecision, TrustOrigin, TrustState,
    TrustedWorkspace, UntrustedScripts, WorkspaceTrust,
};
pub use settings::{ClientCert, EffectiveSettings, RequestSettings};
pub use spec::{
    ApiDesignOpen, DocBody, DocOperation, DocParam, DocResponse, DocServer, DocTag, SpecChanged,
    SpecDoc, SpecEntry, SpecLink, SpecLint, SpecProblem, SpecSeverity, SpecText, SyncAdd,
    SyncConflict, SyncGroup, SyncMove, SyncOrphan, SyncPlan, SyncReport, SyncUndone, SyncUpdate,
};
pub use templates::{
    SnippetDef, TemplateContent, TemplateInfo, TemplateKind, TemplateList, TemplateSaved,
    TemplatesChanged,
};
pub use tree::{
    ConflictChoice, ConflictKind, DeleteReceipt, EnvDeleteReceipt, ExampleDeleteReceipt,
    LocalState, NewItem, NodeKind, ParentRef, RequestConflict, RequestDraft, SettingsTarget,
    TabState, TreeNode, UndoId, WorkspaceEvent, WorkspaceSnapshot, WorkspaceTemplate,
    WorkspaceTree,
};
pub use user::{
    FileChangePolicy, HttpSettings, LayoutPrefs, MenuBinding, Orientation, ShortcutBinding, Theme,
    UserSettings,
};
pub use vars::{
    EnvColor, EnvSources, Environment, EnvironmentSelection, EnvironmentSnapshot, HeaderOrigin,
    HeaderOriginKind, InheritedHeader, InheritedState, ItemConfig, KvPart, PromptField,
    SendContext, TemplateField, TemplateIssue, VarLayer, VarScopes, Variable, VariableContext,
    VariableInfo, Variables, utf16_span,
};
pub use view::{
    AutoHeader, BodyInfo, ErrorInfo, ResponseEvent, ResponseView, SearchHit, SearchQuery, TextMode,
    TextPage,
};
pub use workspaces::{WorkspaceEntry, WorkspaceEnv, WorkspaceInfo};
pub use yaml::{ModelError, from_yaml, to_yaml};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// Highest manifest format version this build reads and writes.
pub const CURRENT_FORMAT_VERSION: u32 = 11;

/// Format version a newly created workspace gets; raised only when a feature needs it.
pub const CREATE_FORMAT_VERSION: u32 = 1;

/// Unknown keys kept verbatim so a load→save never drops data.
pub type Extra = serde_json::Map<String, serde_json::Value>;

// Serde is implemented by hand rather than via ulid's `serde` feature, which only
// compiles with ulid's `std` (rand) feature.
/// Stable identifier of a workspace node, serialized as a ULID string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[repr(transparent)]
pub struct Id(ulid::Ulid);

impl Serialize for Id {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut buf = [0; ulid::ULID_LEN];
        serializer.serialize_str(self.0.array_to_str(&mut buf))
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct IdVisitor;
        impl serde::de::Visitor<'_> for IdVisitor {
            type Value = Id;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a ULID string")
            }
            fn visit_str<E: serde::de::Error>(self, s: &str) -> Result<Id, E> {
                s.parse().map_err(E::custom)
            }
        }
        deserializer.deserialize_str(IdVisitor)
    }
}

/// Generating fresh ids needs an RNG, so it sits behind the `gen` feature; pure
/// consumers (e.g. the template engine) only parse and compare ids.
#[cfg(feature = "gen")]
impl Id {
    pub fn new() -> Self {
        Self(ulid::Ulid::generate())
    }

    /// A fresh id larger than every id this function returned before in this process,
    /// even within one millisecond: ids made in order sort in that order.
    pub fn monotonic() -> Self {
        static NEXT: std::sync::Mutex<ulid::Generator> =
            std::sync::Mutex::new(ulid::Generator::new());
        let mut next = NEXT
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Self(
            next.generate()
                .unwrap_or_else(ulid::Overflow::commit_overflow_increment),
        )
    }
}

impl Id {
    /// The Unix time in milliseconds the id was made at.
    pub fn unix_ms(&self) -> i64 {
        i64::try_from(self.0.timestamp_ms()).unwrap_or(i64::MAX)
    }
}

#[cfg(feature = "gen")]
impl Default for Id {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Id {
    type Err = ulid::DecodeError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        ulid::Ulid::from_string(s).map(Self)
    }
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Workspace {
    pub id: Id,
    pub name: String,
    pub format_version: u32,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    pub settings: RequestSettings,
    /// Environment made active when a checkout opens without one (`sendrook.yaml`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_env: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub collections: Vec<Collection>,
    /// Global variables (`sendrook.yaml` `variables:`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    /// Loaded from `environments/*.env.yaml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub environments: Vec<Environment>,
    /// Saved response examples by id, loaded from `*.example.yaml` files.
    #[serde(skip)]
    pub examples: BTreeMap<Id, Example>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Collection {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Auth::is_inherit")]
    pub auth: Auth,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    pub settings: RequestSettings,
    /// Markdown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    /// Inherited by every request below.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<KeyValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Scripts::is_empty")]
    pub scripts: Scripts,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Folder {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "Auth::is_inherit")]
    pub auth: Auth,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    pub settings: RequestSettings,
    /// Markdown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    /// Inherited by every request below.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<KeyValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    #[serde(default, skip_serializing_if = "Scripts::is_empty")]
    pub scripts: Scripts,
    #[serde(flatten)]
    pub extra: Extra,
}

// Items are built and matched everywhere; boxing would only complicate that.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    Folder(Folder),
    Request(Request),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Request {
    pub id: Id,
    pub name: String,
    #[serde(default, skip_serializing_if = "RequestKind::is_http")]
    pub kind: RequestKind,
    pub method: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<KeyValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path_params: Vec<KeyValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headers: Vec<KeyValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_auto_headers: Vec<String>,
    #[serde(default, skip_serializing_if = "Body::is_none")]
    pub body: Body,
    /// WebSocket/SSE connection settings and saved messages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub realtime: Option<RealtimeSpec>,
    /// gRPC source, method and message; kept when the kind changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grpc: Option<GrpcSpec>,
    /// MCP transport and call; kept when the kind changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpSpec>,
    /// GraphQL subscription over WebSocket; kept when the kind changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphql_ws: Option<GraphqlWsSpec>,
    /// Socket.IO connection, listeners and saved emits; kept when the kind changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub socketio: Option<SocketioSpec>,
    /// MQTT connection, subscriptions and saved publishes; kept when the kind changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mqtt: Option<MqttSpec>,
    /// SOAP WSDL and operation; kept when the kind changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub soap: Option<SoapSpec>,
    #[serde(default, skip_serializing_if = "Auth::is_inherit")]
    pub auth: Auth,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    pub settings: RequestSettings,
    /// Markdown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Scripts::is_empty")]
    pub scripts: Scripts,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assertions: Vec<Assertion>,
    #[serde(flatten)]
    pub extra: Extra,
}

#[cfg(feature = "gen")]
impl Request {
    /// A new request with a fresh id: GraphQL is a `POST` with an empty GraphQL body,
    /// WebSocket/SSE a `GET` with default realtime settings, Socket.IO and MQTT a `GET`
    /// with a default spec, SOAP a `POST` of the empty envelope with a default spec,
    /// HTTP an empty `GET`.
    pub fn new_of_kind(name: &str, kind: RequestKind) -> Request {
        let (method, body, realtime) = match kind {
            RequestKind::Http | RequestKind::Socketio | RequestKind::Mqtt => {
                ("GET", Body::None, None)
            }
            RequestKind::Soap => ("POST", Body::soap_empty(), None),
            RequestKind::Graphql => ("POST", Body::graphql_empty(), None),
            RequestKind::Grpc | RequestKind::Mcp => ("POST", Body::None, None),
            RequestKind::Websocket | RequestKind::Sse => {
                ("GET", Body::None, Some(RealtimeSpec::default()))
            }
        };
        let grpc = (kind == RequestKind::Grpc).then(GrpcSpec::default);
        let socketio = (kind == RequestKind::Socketio).then(SocketioSpec::default);
        let mqtt = (kind == RequestKind::Mqtt).then(MqttSpec::default);
        let soap = (kind == RequestKind::Soap).then(SoapSpec::default);
        let mcp = (kind == RequestKind::Mcp).then(|| McpSpec {
            transport: McpTransport::stdio(""),
            call: None,
            extra: Extra::new(),
        });
        Request {
            id: Id::new(),
            name: name.into(),
            kind,
            method: method.into(),
            url: String::new(),
            params: vec![],
            path_params: vec![],
            headers: vec![],
            disabled_auto_headers: vec![],
            body,
            realtime,
            grpc,
            mcp,
            graphql_ws: None,
            socketio,
            mqtt,
            soap,
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            description: String::new(),
            scripts: Scripts::default(),
            assertions: vec![],
            extra: Extra::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl KeyValue {
    /// Enabled row without extra keys.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled: true,
            description: None,
            extra: Extra::new(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Body {
    #[default]
    None,
    Raw {
        lang: RawLang,
        text: String,
        #[serde(flatten)]
        extra: Extra,
    },
    FormUrlencoded {
        fields: Vec<KeyValue>,
        #[serde(flatten)]
        extra: Extra,
    },
    Multipart {
        parts: Vec<MultipartPart>,
        #[serde(flatten)]
        extra: Extra,
    },
    /// `path` is relative to the workspace root.
    Binary {
        path: String,
        #[serde(flatten)]
        extra: Extra,
    },
    /// Sent as a JSON `{query, variables, operationName}` POST body.
    Graphql {
        query: String,
        /// JSON text of the variables object; empty = none.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        variables: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        operation_name: Option<String>,
        #[serde(flatten)]
        extra: Extra,
    },
}

impl Body {
    fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Raw XML holding [`SOAP11_EMPTY_ENVELOPE`].
    pub fn soap_empty() -> Self {
        Self::raw(RawLang::Xml, SOAP11_EMPTY_ENVELOPE)
    }

    pub fn raw(lang: RawLang, text: impl Into<String>) -> Self {
        Self::Raw {
            lang,
            text: text.into(),
            extra: Extra::new(),
        }
    }

    pub fn form_urlencoded(fields: Vec<KeyValue>) -> Self {
        Self::FormUrlencoded {
            fields,
            extra: Extra::new(),
        }
    }

    pub fn multipart(parts: Vec<MultipartPart>) -> Self {
        Self::Multipart {
            parts,
            extra: Extra::new(),
        }
    }

    pub fn binary(path: impl Into<String>) -> Self {
        Self::Binary {
            path: path.into(),
            extra: Extra::new(),
        }
    }

    /// A GraphQL body with no query, variables or operation.
    pub fn graphql_empty() -> Self {
        Self::Graphql {
            query: String::new(),
            variables: String::new(),
            operation_name: None,
            extra: Extra::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum RawLang {
    Json,
    Xml,
    Text,
    Html,
    Javascript,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MultipartPart {
    pub name: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    pub value: PartValue,
    #[serde(flatten)]
    pub extra: Extra,
}

impl MultipartPart {
    /// Enabled part without extra keys.
    pub fn new(name: impl Into<String>, value: PartValue) -> Self {
        Self {
            name: name.into(),
            enabled: true,
            value,
            extra: Extra::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PartValue {
    Text {
        value: String,
        #[serde(flatten)]
        extra: Extra,
    },
    File {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_type: Option<String>,
        #[serde(flatten)]
        extra: Extra,
    },
}

impl PartValue {
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text {
            value: value.into(),
            extra: Extra::new(),
        }
    }

    pub fn file(path: impl Into<String>, content_type: Option<String>) -> Self {
        Self::File {
            path: path.into(),
            content_type,
            extra: Extra::new(),
        }
    }
}
