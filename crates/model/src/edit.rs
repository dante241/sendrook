use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    Assertion, Auth, Body, Extra, GraphqlWsSpec, GrpcSpec, KeyValue, McpSpec, McpTransport,
    MqttSpec, RawLang, RealtimeSpec, Request, RequestKind, RequestSettings, Scripts, SoapSpec,
    SocketioSpec, url,
};

/// One user edit of a request, applied by [`Request::apply`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum RequestEdit {
    Name(String),
    Method(String),
    Url(String),
    Params(Vec<KeyValue>),
    PathParams(Vec<KeyValue>),
    Headers(Vec<KeyValue>),
    DisabledAutoHeaders(Vec<String>),
    Body(Body),
    Settings(RequestSettings),
    Description(String),
    Auth(Auth),
    Scripts(Scripts),
    Assertions(Vec<Assertion>),
    /// Changes the request kind, converting the body without losing data.
    Kind(RequestKind),
    Realtime(Option<RealtimeSpec>),
    Grpc(Option<GrpcSpec>),
    Mcp(Option<McpSpec>),
    GraphqlWs(Option<GraphqlWsSpec>),
    Socketio(Option<SocketioSpec>),
    Mqtt(Option<MqttSpec>),
    Soap(Option<SoapSpec>),
}

impl Request {
    /// Applies `edit`, keeping `url`, `params` and `path_params` in sync.
    ///
    /// `url` never holds a query: a `Url` edit moves it into `params` (disabled
    /// rows, absent from the URL text, are kept; enabled rows matched by key,
    /// else by position, keep their description and extra keys) and rebuilds
    /// `path_params` from the `:name` segments, keeping values by name.
    pub fn apply(&mut self, edit: RequestEdit) {
        match edit {
            RequestEdit::Name(v) => self.name = v,
            RequestEdit::Auth(v) => self.auth = v,
            RequestEdit::Method(v) => self.method = v,
            RequestEdit::Url(v) => {
                let (base, mut params) = url::split_url(&v);
                let (old, disabled): (Vec<_>, Vec<_>) =
                    self.params.drain(..).partition(|p| p.enabled);
                keep_param_metadata(&mut params, old);
                params.extend(disabled);
                self.params = params;
                self.path_params = url::path_params(&base)
                    .into_iter()
                    .map(|name| {
                        self.path_params
                            .iter()
                            .find(|p| p.key == name)
                            .cloned()
                            .unwrap_or_else(|| KeyValue::new(name, ""))
                    })
                    .collect();
                self.url = base;
            }
            RequestEdit::Params(v) => self.params = v,
            RequestEdit::PathParams(v) => self.path_params = v,
            RequestEdit::Headers(v) => self.headers = v,
            RequestEdit::DisabledAutoHeaders(v) => self.disabled_auto_headers = v,
            RequestEdit::Body(v) => self.body = v,
            RequestEdit::Settings(v) => self.settings = v,
            RequestEdit::Description(v) => self.description = v,
            RequestEdit::Scripts(v) => self.scripts = v,
            RequestEdit::Assertions(v) => self.assertions = v,
            RequestEdit::Kind(v) => self.change_kind(v),
            RequestEdit::Realtime(v) => self.realtime = v,
            RequestEdit::Grpc(v) => self.grpc = v,
            RequestEdit::Mcp(v) => self.mcp = v,
            RequestEdit::GraphqlWs(v) => self.graphql_ws = v,
            RequestEdit::Socketio(v) => self.socketio = v,
            RequestEdit::Mqtt(v) => self.mqtt = v,
            RequestEdit::Soap(v) => self.soap = v,
        }
    }

    /// GraphQL lifts a Raw JSON `{query, variables, operationName}` body (else starts
    /// empty) and sends `POST`; HTTP lowers a GraphQL body to pretty Raw JSON;
    /// WebSocket/SSE keep body and method and get default realtime settings; gRPC gets
    /// a default spec and MCP a transport chosen by the URL scheme (HTTP for
    /// `http(s)://`, else stdio); Socket.IO and MQTT a default spec, keeping body and
    /// method; SOAP sends `POST` with the empty envelope unless the body is already
    /// Raw XML, and gets a default spec. Specs already there are kept, whatever the kind.
    fn change_kind(&mut self, kind: RequestKind) {
        if kind == self.kind {
            return;
        }
        match kind {
            RequestKind::Graphql => {
                if !matches!(self.body, Body::Graphql { .. }) {
                    self.body = lift_graphql(&self.body).unwrap_or_else(Body::graphql_empty);
                }
                self.method = "POST".into();
            }
            RequestKind::Http => {
                if let Body::Graphql {
                    query,
                    variables,
                    operation_name,
                    ..
                } = &self.body
                {
                    self.body = lower_graphql(query, variables, operation_name.as_deref());
                }
            }
            RequestKind::Websocket | RequestKind::Sse => {
                self.realtime.get_or_insert_with(RealtimeSpec::default);
            }
            RequestKind::Grpc => {
                self.grpc.get_or_insert_with(GrpcSpec::default);
            }
            RequestKind::Socketio => {
                self.socketio.get_or_insert_with(SocketioSpec::default);
            }
            RequestKind::Mqtt => {
                self.mqtt.get_or_insert_with(MqttSpec::default);
            }
            RequestKind::Soap => {
                if !matches!(
                    self.body,
                    Body::Raw {
                        lang: RawLang::Xml,
                        ..
                    }
                ) {
                    self.body = Body::soap_empty();
                }
                self.method = "POST".into();
                self.soap.get_or_insert_with(SoapSpec::default);
            }
            RequestKind::Mcp => {
                let web = ["http://", "https://"].iter().any(|s| {
                    self.url
                        .get(..s.len())
                        .is_some_and(|p| p.eq_ignore_ascii_case(s))
                });
                self.mcp.get_or_insert_with(|| McpSpec {
                    transport: if web {
                        McpTransport::http()
                    } else {
                        McpTransport::stdio("")
                    },
                    call: None,
                    extra: Extra::new(),
                });
            }
        }
        self.kind = kind;
    }
}

/// The GraphQL body of a Raw JSON body whose `query` is a string.
fn lift_graphql(body: &Body) -> Option<Body> {
    let Body::Raw {
        lang: RawLang::Json,
        text,
        ..
    } = body
    else {
        return None;
    };
    let v: Value = serde_json::from_str(text).ok()?;
    let query = v.get("query")?.as_str()?.to_owned();
    let variables = match v.get("variables") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    let operation_name = v
        .get("operationName")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Some(Body::Graphql {
        query,
        variables,
        operation_name,
        extra: Extra::new(),
    })
}

/// Pretty Raw JSON `{query, variables, operationName}`; empty parts are left out and
/// variables that are not valid JSON are kept as a string.
fn lower_graphql(query: &str, variables: &str, operation_name: Option<&str>) -> Body {
    #[derive(Serialize)]
    struct Lowered<'a> {
        query: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        variables: Option<Value>,
        #[serde(rename = "operationName", skip_serializing_if = "Option::is_none")]
        operation_name: Option<&'a str>,
    }
    let variables = (!variables.trim().is_empty()).then(|| {
        serde_json::from_str(variables).unwrap_or_else(|_| Value::String(variables.into()))
    });
    let lowered = Lowered {
        query,
        variables,
        operation_name,
    };
    Body::raw(
        RawLang::Json,
        serde_json::to_string_pretty(&lowered).unwrap_or_default(),
    )
}

/// Copies `description` and extra keys from `old` rows onto `params`: first to
/// rows with the same key, then remaining rows by position (a renamed key).
fn keep_param_metadata(params: &mut [KeyValue], old: Vec<KeyValue>) {
    let mut old: Vec<Option<KeyValue>> = old.into_iter().map(Some).collect();
    let mut matched = vec![false; params.len()];
    for (p, done) in params.iter_mut().zip(&mut matched) {
        if let Some(o) = old
            .iter_mut()
            .find(|o| o.as_ref().is_some_and(|o| o.key == p.key))
            .and_then(Option::take)
        {
            (p.description, p.extra, *done) = (o.description, o.extra, true);
        }
    }
    for ((p, done), o) in params.iter_mut().zip(matched).zip(old) {
        if let (false, Some(o)) = (done, o) {
            (p.description, p.extra) = (o.description, o.extra);
        }
    }
}
