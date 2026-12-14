//! `.bru` blocks mapped onto requests, auth, bodies and variables. Blocks with no
//! model counterpart are kept verbatim in `extra.bruno.<block>` with a warning.

use sendrook_model::url::split_url;
use sendrook_model::{
    ApiKeyAuth, Assertion, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body,
    Diagnostic, DigestAuth, Extra, Id, KeyValue, MultipartPart, OAuth2Auth, OAuth2ClientAuth,
    OAuth2Grant, PartValue, RawLang, Request, RequestSettings, Variable,
};
use serde_json::Value;

use super::assert;
use super::block::{Block, Row};
use crate::ImportError;

const METHODS: [&str; 9] = [
    "get", "post", "put", "delete", "patch", "options", "head", "connect", "trace",
];

/// Warnings collected while mapping the files of one import.
#[derive(Default)]
pub(crate) struct Mapper {
    pub warnings: Vec<Diagnostic>,
}

/// The blocks of one file and which of them a mapping consumed.
pub(crate) struct Blocks<'a> {
    blocks: &'a [Block],
    used: Vec<bool>,
    file: &'a str,
}

impl<'a> Blocks<'a> {
    pub fn new(blocks: &'a [Block], file: &'a str) -> Self {
        Self {
            blocks,
            used: vec![false; blocks.len()],
            file,
        }
    }

    /// The first block named `name`, marked consumed.
    fn take(&mut self, name: &str) -> Option<&'a Block> {
        let i = self
            .blocks
            .iter()
            .enumerate()
            .position(|(i, b)| !self.used[i] && b.name == name)?;
        self.used[i] = true;
        Some(&self.blocks[i])
    }

    fn take_rows(&mut self, name: &str) -> Result<Vec<Row>, ImportError> {
        match self.take(name) {
            Some(block) => block.rows(self.file),
            None => Ok(Vec::new()),
        }
    }
}

/// `meta.name` and `meta.seq` of a file (the block is not consumed).
pub(crate) fn meta(
    blocks: &[Block],
    file: &str,
) -> Result<(Option<String>, Option<f64>), ImportError> {
    let Some(meta) = blocks.iter().find(|b| b.name == "meta") else {
        return Ok((None, None));
    };
    let rows = meta.rows(file)?;
    let get = |key: &str| rows.iter().find(|r| r.key == key).map(|r| r.value.clone());
    let seq = get("seq").and_then(|s| s.parse::<f64>().ok());
    Ok((get("name"), seq))
}

fn rows_to_kv(rows: Vec<Row>) -> Vec<KeyValue> {
    rows.into_iter()
        .map(|r| KeyValue {
            key: r.key,
            value: r.value,
            enabled: r.enabled,
            description: r.description,
            extra: Extra::new(),
        })
        .collect()
}

fn rows_to_vars(rows: Vec<Row>) -> Vec<Variable> {
    rows.into_iter()
        .map(|r| Variable {
            key: r.key,
            value: r.value,
            enabled: r.enabled,
            prompt: false,
            secret: false,
            description: r.description,
            extra: Extra::new(),
        })
        .collect()
}

/// Headers, auth and `vars:pre-request` variables of `collection.bru`/`folder.bru`.
pub(crate) struct Node {
    pub headers: Vec<KeyValue>,
    pub auth: Auth,
    pub variables: Vec<Variable>,
    pub extra: Extra,
}

impl Mapper {
    fn warn(&mut self, code: &str, location: &str, message: String) -> &mut Diagnostic {
        self.warnings
            .push(Diagnostic::new(code, message).arg("location", location));
        let last = self.warnings.len() - 1;
        &mut self.warnings[last]
    }

    /// A request file; `name` is used when `meta.name` is missing.
    pub fn request(
        &mut self,
        mut blocks: Blocks<'_>,
        name: String,
        location: &str,
    ) -> Result<Request, ImportError> {
        let file = blocks.file;
        blocks.take("meta");
        let (method, http) = METHODS
            .iter()
            .find_map(|m| blocks.take(m).map(|b| (m.to_ascii_uppercase(), b)))
            .ok_or_else(|| ImportError::Invalid {
                location: if file.is_empty() {
                    location.to_owned()
                } else {
                    file.to_owned()
                },
                reason: "no method block (get, post, …)".into(),
            })?;
        let http = http.rows(file)?;
        let get = |key: &str| {
            http.iter()
                .find(|r| r.key == key)
                .map_or("", |r| r.value.as_str())
        };
        let (url, url_params) = split_url(get("url"));
        let query = blocks.take("params:query");
        let params = match query {
            Some(block) => rows_to_kv(block.rows(file)?),
            None => url_params,
        };
        let path_params = rows_to_kv(blocks.take_rows("params:path")?);
        let headers = rows_to_kv(blocks.take_rows("headers")?);
        let auth_mode = match get("auth") {
            "" => "none",
            mode => mode,
        };
        let auth = self.auth(&mut blocks, auth_mode, location)?;
        let body = self.body(&mut blocks, get("body"), location)?;
        let (assertions, kept) = self.assertions(blocks.take_rows("assert")?, location);
        let mut extra = self.keep_rest(&blocks, location);
        if !kept.is_empty() {
            let bruno = extra
                .entry("bruno")
                .or_insert_with(|| Value::Object(serde_json::Map::new()));
            if let Value::Object(bruno) = bruno {
                bruno.insert("assert".into(), Value::String(kept.join("\n")));
            }
        }
        Ok(Request {
            kind: crate::kind_of(&body),
            realtime: None,
            grpc: None,
            mcp: None,
            graphql_ws: None,
            socketio: None,
            mqtt: None,
            soap: None,
            id: Id::new(),
            name,
            method,
            url,
            params,
            path_params,
            headers,
            disabled_auto_headers: vec![],
            body,
            auth,
            settings: RequestSettings::default(),
            description: String::new(),
            extra,
            scripts: Default::default(),
            assertions,
        })
    }

    /// `assert` rows as assertions; rows with another operator come back as
    /// `.bru` lines, each with `import.assertion_kept`.
    fn assertions(&mut self, rows: Vec<Row>, location: &str) -> (Vec<Assertion>, Vec<String>) {
        let mut mapped = Vec::new();
        let mut kept = Vec::new();
        for row in rows {
            match assert::assertion(&row) {
                Ok(a) => mapped.push(a),
                Err(operator) => {
                    let operator = operator.to_owned();
                    self.warn(
                        "import.assertion_kept",
                        location,
                        format!("{location}: assertion operator {operator} kept but not used"),
                    )
                    .args
                    .insert("operator".into(), operator);
                    kept.push(assert::line(&row));
                }
            }
        }
        (mapped, kept)
    }

    /// `collection.bru` / `folder.bru`.
    pub fn node(&mut self, mut blocks: Blocks<'_>, location: &str) -> Result<Node, ImportError> {
        blocks.take("meta");
        let headers = rows_to_kv(blocks.take_rows("headers")?);
        let auth = match blocks.take("auth") {
            Some(block) => {
                let rows = block.rows(blocks.file)?;
                let mode = rows
                    .iter()
                    .find(|r| r.key == "mode")
                    .map_or(String::new(), |r| r.value.clone());
                self.auth(&mut blocks, &mode, location)?
            }
            None => Auth::Inherit,
        };
        let variables = rows_to_vars(blocks.take_rows("vars:pre-request")?);
        let extra = self.keep_rest(&blocks, location);
        Ok(Node {
            headers,
            auth,
            variables,
            extra,
        })
    }

    /// Variables of an environment file; `vars:secret` names become empty secret
    /// variables with a warning.
    pub fn environment(
        &mut self,
        mut blocks: Blocks<'_>,
        location: &str,
    ) -> Result<(Vec<Variable>, Extra), ImportError> {
        let mut variables = rows_to_vars(blocks.take_rows("vars")?);
        if let Some(secret) = blocks.take("vars:secret") {
            for (key, enabled) in secret.items() {
                self.warn(
                    "import.bruno_secret_empty",
                    location,
                    format!("{location}: secret {key} imported empty, set its value"),
                )
                .args
                .insert("key".into(), key.clone());
                variables.push(Variable {
                    key,
                    value: String::new(),
                    enabled,
                    prompt: false,
                    secret: true,
                    description: None,
                    extra: Extra::new(),
                });
            }
        }
        Ok((variables, self.keep_rest(&blocks, location)))
    }

    /// Unconsumed blocks as `extra.bruno.<block>` text: scripts and tests warn
    /// `import.script_kept`, the rest `import.block_kept`.
    fn keep_rest(&mut self, blocks: &Blocks<'_>, location: &str) -> Extra {
        let mut kept = serde_json::Map::new();
        for (block, used) in blocks.blocks.iter().zip(&blocks.used) {
            if *used {
                continue;
            }
            let text = block.text();
            match kept.get_mut(&block.name) {
                Some(Value::String(old)) => {
                    old.push('\n');
                    old.push_str(&text);
                }
                _ => {
                    kept.insert(block.name.clone(), Value::String(text));
                }
            }
            if block.name.starts_with("script:") || block.name == "tests" {
                self.warn(
                    "import.script_kept",
                    location,
                    format!("{location}: {} kept but not run", block.name),
                );
            } else {
                self.warn(
                    "import.block_kept",
                    location,
                    format!("{location}: block {} kept but not used", block.name),
                )
                .args
                .insert("block".into(), block.name.clone());
            }
        }
        let mut extra = Extra::new();
        if !kept.is_empty() {
            extra.insert("bruno".into(), Value::Object(kept));
        }
        extra
    }

    fn auth(
        &mut self,
        blocks: &mut Blocks<'_>,
        mode: &str,
        location: &str,
    ) -> Result<Auth, ImportError> {
        let block = format!("auth:{mode}");
        let rows = match mode {
            "inherit" => return Ok(Auth::Inherit),
            "" | "none" => return Ok(Auth::None),
            _ => blocks.take_rows(&block)?,
        };
        let get = |key: &str| {
            rows.iter()
                .find(|r| r.key == key)
                .map(|r| r.value.clone())
                .unwrap_or_default()
        };
        let opt = |key: &str| Some(get(key)).filter(|v| !v.is_empty());
        let auth = match mode {
            "basic" => Auth::Basic(BasicAuth {
                username: get("username"),
                password: get("password"),
                extra: Extra::new(),
            }),
            "bearer" => Auth::Bearer(BearerAuth {
                token: get("token"),
                prefix: None,
                extra: Extra::new(),
            }),
            "apikey" => Auth::ApiKey(ApiKeyAuth {
                key: get("key"),
                value: get("value"),
                add_to: if get("placement") == "queryparams" {
                    AuthPlacement::Query
                } else {
                    AuthPlacement::Header
                },
                extra: Extra::new(),
            }),
            "digest" => Auth::Digest(DigestAuth {
                username: get("username"),
                password: get("password"),
                algorithm: None,
                qop: None,
                extra: Extra::new(),
            }),
            "awsv4" => {
                let mut extra = Extra::new();
                if let Some(profile) = opt("profileName") {
                    extra.insert("profileName".into(), Value::String(profile));
                }
                Auth::AwsSigv4(AwsSigV4Auth {
                    access_key: get("accessKeyId"),
                    secret_key: get("secretAccessKey"),
                    session_token: opt("sessionToken"),
                    region: get("region"),
                    service: get("service"),
                    add_to: AuthPlacement::Header,
                    extra,
                })
            }
            "oauth2" => {
                let (grant, pkce) = match get("grant_type").as_str() {
                    "authorization_code" => {
                        (Some(OAuth2Grant::AuthorizationCode), get("pkce") == "true")
                    }
                    "client_credentials" => (Some(OAuth2Grant::ClientCredentials), false),
                    "password" => (Some(OAuth2Grant::Password), false),
                    _ => (None, false),
                };
                match grant {
                    Some(grant) => Auth::Oauth2(OAuth2Auth {
                        grant,
                        token_url: get("access_token_url"),
                        auth_url: opt("authorization_url"),
                        device_url: None,
                        client_id: get("client_id"),
                        client_secret: opt("client_secret"),
                        scope: opt("scope"),
                        audience: None,
                        resource: None,
                        username: opt("username"),
                        password: opt("password"),
                        pkce,
                        callback_url: opt("callback_url"),
                        client_auth: if get("credentials_placement") == "body" {
                            OAuth2ClientAuth::Body
                        } else {
                            OAuth2ClientAuth::Basic
                        },
                        token_prefix: opt("token_header_prefix"),
                        add_to: if get("token_placement") == "url" {
                            AuthPlacement::Query
                        } else {
                            AuthPlacement::Header
                        },
                        auto_refresh: get("auto_refresh_token") == "true",
                        extra_params: None,
                        extra: Extra::new(),
                    }),
                    None => self.auth_unsupported(location, mode),
                }
            }
            _ => self.auth_unsupported(location, mode),
        };
        Ok(auth)
    }

    fn auth_unsupported(&mut self, location: &str, kind: &str) -> Auth {
        self.warn(
            "import.auth_unsupported",
            location,
            format!("{location}: auth {kind} not supported, set to none"),
        )
        .args
        .insert("kind".into(), kind.into());
        Auth::None
    }

    fn body(
        &mut self,
        blocks: &mut Blocks<'_>,
        mode: &str,
        location: &str,
    ) -> Result<Body, ImportError> {
        let raw = |blocks: &mut Blocks<'_>, name: &str, lang: RawLang| {
            blocks
                .take(name)
                .map_or(Body::None, |b| Body::raw(lang, b.text()))
        };
        let body = match mode {
            "json" => raw(blocks, "body:json", RawLang::Json),
            "text" => raw(blocks, "body:text", RawLang::Text),
            "xml" => raw(blocks, "body:xml", RawLang::Xml),
            "sparql" => raw(blocks, "body:sparql", RawLang::Text),
            "graphql" => {
                let mut text = |name: &str| blocks.take(name).map(|b| b.text()).unwrap_or_default();
                Body::Graphql {
                    query: text("body:graphql"),
                    variables: text("body:graphql:vars"),
                    operation_name: None,
                    extra: Extra::new(),
                }
            }
            "formUrlEncoded" => {
                Body::form_urlencoded(rows_to_kv(blocks.take_rows("body:form-urlencoded")?))
            }
            "multipartForm" => {
                let parts = blocks
                    .take_rows("body:multipart-form")?
                    .into_iter()
                    .flat_map(part)
                    .collect();
                Body::multipart(parts)
            }
            "file" => blocks
                .take_rows("body:file")?
                .into_iter()
                .filter(|r| r.enabled)
                .find_map(|r| file_path(&r.value).map(str::to_owned))
                .map_or(Body::None, Body::binary),
            _ => Body::None,
        };
        // Workspace-relative paths only: absolute paths and `..` escape it.
        let mut check = |path: &str| {
            self.warnings
                .extend(crate::file_outside_workspace(path, location));
        };
        match &body {
            Body::Binary { path, .. } => check(path),
            Body::Multipart { parts, .. } => {
                for part in parts {
                    if let PartValue::File { path, .. } = &part.value {
                        check(path);
                    }
                }
            }
            _ => {}
        }
        Ok(body)
    }
}

/// `@file(path)` → `path`.
fn file_path(value: &str) -> Option<&str> {
    value.strip_prefix("@file(")?.strip_suffix(')')
}

/// A multipart row; `@file(a|b)` gives one file part per path.
fn part(row: Row) -> Vec<MultipartPart> {
    let value = |v: PartValue| MultipartPart {
        name: row.key.clone(),
        enabled: row.enabled,
        value: v,
        extra: Extra::new(),
    };
    match file_path(&row.value) {
        Some(paths) => paths
            .split('|')
            .map(|path| {
                value(PartValue::File {
                    path: path.to_owned(),
                    content_type: row.content_type.clone(),
                    extra: Extra::new(),
                })
            })
            .collect(),
        None => {
            let mut extra = Extra::new();
            if let Some(kind) = &row.content_type {
                extra.insert("content_type".into(), Value::String(kind.clone()));
            }
            vec![value(PartValue::Text {
                value: row.value.clone(),
                extra,
            })]
        }
    }
}
