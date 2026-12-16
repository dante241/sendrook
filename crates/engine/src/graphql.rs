//! GraphQL schema introspection of a request's endpoint, cached per workspace session.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{Body, Extra, GraphqlSchemaInfo, Id, RequestKind, ResponseBody, SendContext};
use serde_json::Value;

use crate::drafts::current;
use crate::send::{ExecutionResult, Ran, ScopeScripts, SendScope};
use crate::vars::effective_env;
use crate::{CancellationToken, Engine, EngineError};

/// Largest introspection response accepted, in decoded body bytes.
pub const SCHEMA_MAX_BYTES: usize = 8 * 1024 * 1024;

/// What a GraphQL operation does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperationType {
    Query,
    Mutation,
    Subscription,
}

/// The type of the operation of `query` that a send runs: the one named
/// `operation_name`, else the only one. An empty name is no name.
pub fn operation_type(
    query: &str,
    operation_name: Option<&str>,
) -> Result<OperationType, EngineError> {
    let operation_name = operation_name.filter(|n| !n.is_empty());
    let ops = operations(query);
    let found = match operation_name {
        Some(name) => ops.iter().find(|(n, _)| *n == Some(name)),
        None if ops.len() == 1 => ops.first(),
        None => None,
    };
    found
        .map(|&(_, t)| t)
        .ok_or_else(|| EngineError::GraphqlOperationNotFound {
            name: operation_name.unwrap_or_default().to_owned(),
        })
}

/// Significant tokens of a GraphQL document: names and brackets. Comments,
/// strings, block strings and every other punctuator are skipped.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Token<'a> {
    Name(&'a str),
    Open(u8),
    Close(u8),
}

fn tokens(doc: &str) -> impl Iterator<Item = Token<'_>> {
    let b = doc.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < b.len() {
            let c = b[i];
            match c {
                b'#' => {
                    while i < b.len() && b[i] != b'\n' && b[i] != b'\r' {
                        i += 1;
                    }
                }
                b'"' if b[i..].starts_with(b"\"\"\"") => {
                    i += 3;
                    while i < b.len() && !b[i..].starts_with(b"\"\"\"") {
                        i += if b[i..].starts_with(b"\\\"\"\"") {
                            4
                        } else {
                            1
                        };
                    }
                    i += 3;
                }
                b'"' => {
                    i += 1;
                    while i < b.len() && !matches!(b[i], b'"' | b'\n' | b'\r') {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    i += 1;
                }
                b'{' | b'(' => {
                    i += 1;
                    return Some(Token::Open(c));
                }
                b'}' | b')' => {
                    i += 1;
                    return Some(Token::Close(c));
                }
                b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
                    let start = i;
                    while i < b.len() && (b[i] == b'_' || b[i].is_ascii_alphanumeric()) {
                        i += 1;
                    }
                    return Some(Token::Name(&doc[start..i]));
                }
                _ => i += 1,
            }
        }
        None
    })
}

/// The operations of `doc` in order, with their names: the keyword of each
/// top-level definition decides; fragments and type-system definitions are not
/// operations.
fn operations(doc: &str) -> Vec<(Option<&str>, OperationType)> {
    let mut ops = Vec::new();
    let mut depth = 0usize;
    // Inside a definition, before its selection set closes.
    let mut in_definition = false;
    let mut iter = tokens(doc).peekable();
    while let Some(token) = iter.next() {
        match token {
            Token::Open(c) => {
                if depth == 0 && !in_definition && c == b'{' {
                    ops.push((None, OperationType::Query));
                    in_definition = true;
                }
                depth += 1;
            }
            Token::Close(c) => {
                depth = depth.saturating_sub(1);
                if depth == 0 && c == b'}' {
                    in_definition = false;
                }
            }
            Token::Name(word) if depth == 0 && !in_definition => {
                in_definition = true;
                let t = match word {
                    "query" => OperationType::Query,
                    "mutation" => OperationType::Mutation,
                    "subscription" => OperationType::Subscription,
                    _ => continue,
                };
                let name = match iter.peek() {
                    Some(&Token::Name(n)) => {
                        iter.next();
                        Some(n)
                    }
                    _ => None,
                };
                ops.push((name, t));
            }
            Token::Name(_) => {}
        }
    }
    ops
}

/// The introspection query of graphql-js (June 2018 spec, no descriptions of
/// directives' repeatability or specifiedBy).
///
/// From `getIntrospectionQuery` of graphql-js, Copyright (c) GraphQL Contributors,
/// MIT License (https://github.com/graphql/graphql-js/blob/main/LICENSE).
pub const INTROSPECTION_QUERY: &str = r#"query IntrospectionQuery {
  __schema {
    queryType { name }
    mutationType { name }
    subscriptionType { name }
    types {
      ...FullType
    }
    directives {
      name
      description
      locations
      args {
        ...InputValue
      }
    }
  }
}

fragment FullType on __Type {
  kind
  name
  description
  fields(includeDeprecated: true) {
    name
    description
    args {
      ...InputValue
    }
    type {
      ...TypeRef
    }
    isDeprecated
    deprecationReason
  }
  inputFields {
    ...InputValue
  }
  interfaces {
    ...TypeRef
  }
  enumValues(includeDeprecated: true) {
    name
    description
    isDeprecated
    deprecationReason
  }
  possibleTypes {
    ...TypeRef
  }
}

fragment InputValue on __InputValue {
  name
  description
  type { ...TypeRef }
  defaultValue
}

fragment TypeRef on __Type {
  kind
  name
  ofType {
    kind
    name
    ofType {
      kind
      name
      ofType {
        kind
        name
        ofType {
          kind
          name
          ofType {
            kind
            name
            ofType {
              kind
              name
              ofType {
                kind
                name
              }
            }
          }
        }
      }
    }
  }
}
"#;

/// Request id, resolved URL and environment id of a fetched schema.
type SchemaKey = (Id, String, Option<Id>);

/// Fetched schemas of the open workspace.
#[derive(Default)]
pub(crate) struct SchemaCache {
    entries: Mutex<HashMap<SchemaKey, GraphqlSchemaInfo>>,
}

impl SchemaCache {
    /// Drops every schema (another workspace was opened).
    pub(crate) fn clear(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<SchemaKey, GraphqlSchemaInfo>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Engine {
    /// The schema of request `id`'s endpoint, from the cache unless `refresh`: an
    /// introspection query sent like the request itself (auth, headers, proxy, TLS;
    /// a console entry, no history, no scripts), its assertions ignored.
    pub async fn graphql_schema(
        &self,
        id: Id,
        ctx: SendContext,
        refresh: bool,
    ) -> Result<GraphqlSchemaInfo, EngineError> {
        let files = self.send_files().await?;
        let env = {
            let s = self.session().await?;
            let kind = current(&s, id)?.request.kind;
            if kind != RequestKind::Graphql {
                return Err(EngineError::SendKindUnsupported { kind });
            }
            effective_env(&s.workspace, &ctx, &files)
        };
        let (url, _) = self.preview_url_in(id, &ctx, &files).await?;
        let key = (id, url, env);
        if !refresh && let Some(info) = self.graphql_schemas.lock().get(&key) {
            return Ok(info.clone());
        }
        let scope = SendScope {
            console: true,
            jar: None,
            scripts: ScopeScripts::Skip,
            body: Some(Body::Graphql {
                query: INTROSPECTION_QUERY.to_owned(),
                variables: String::new(),
                operation_name: Some("IntrospectionQuery".to_owned()),
                extra: Extra::new(),
            }),
            ..SendScope::default()
        };
        let cancel = CancellationToken::new();
        let result = (self.run_scoped(id, ctx, cancel, None, &scope, &mut Ran::default())).await?;
        let ExecutionResult::Completed { mut response, .. } = result else {
            return Err(EngineError::Http(sendrook_http::HttpError::Cancelled));
        };
        let status = response.status;
        let size = response.size.body;
        let body = match &mut response.body {
            _ if size > SCHEMA_MAX_BYTES as u64 => None,
            ResponseBody::Memory(bytes) => Some(Ok(std::mem::take(bytes))),
            ResponseBody::File(path) => {
                let path = path.clone();
                Some(self.blocking(move || std::fs::read(path)).await?)
            }
        };
        self.discard(response).await;
        let Some(body) = body else {
            return Err(EngineError::GraphqlSchemaTooLarge {
                bytes: size,
                max: SCHEMA_MAX_BYTES as u64,
            });
        };
        let body = body.map_err(|e| EngineError::Internal(e.to_string()))?;
        let info = schema_info(status, &body)?;
        self.graphql_schemas.lock().insert(key, info.clone());
        Ok(info)
    }
}

/// The schema of an introspection response, or why there is none.
fn schema_info(status: u16, body: &[u8]) -> Result<GraphqlSchemaInfo, EngineError> {
    let failed = |message: String| EngineError::GraphqlIntrospectionFailed { status, message };
    if !(200..300).contains(&status) {
        let text = String::from_utf8_lossy(body);
        return Err(failed(text.chars().take(200).collect()));
    }
    let mut value: Value = serde_json::from_slice(body)
        .map_err(|e| failed(format!("the response is not JSON: {e}")))?;
    if let Some(message) = value.pointer("/errors/0/message").and_then(Value::as_str) {
        return Err(failed(message.to_owned()));
    }
    let schema = value
        .pointer_mut("/data/__schema")
        .filter(|s| s.is_object())
        .map(Value::take)
        .ok_or_else(|| failed("the response has no data.__schema".to_owned()))?;
    let type_count = schema
        .get("types")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let fetched_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    Ok(GraphqlSchemaInfo {
        fetched_unix_ms,
        type_count: u32::try_from(type_count).unwrap_or(u32::MAX),
        schema_json: schema.to_string(),
    })
}
