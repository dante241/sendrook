//! JSON Schema and OpenAPI files of assertions, compiled once per file version.

use std::collections::HashMap;
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Instant, SystemTime};

use boon::{Compiler, Draft, SchemaIndex, Schemas, UrlLoader, ValidationError};
use sendrook_model::{AssertTarget, Assertion, Diagnostic, Response};
use serde_json::Value;

use super::openapi::{self, Spec};
use super::{Files, Outcome, parse_body};
use crate::Engine;
use crate::paths::{canonical_root, checked};

/// Most errors a failed row lists.
const MAX_ERRORS: usize = 5;

/// Modification time and length of a file.
type Stamp = (SystemTime, u64);

/// Compiled files by canonical path and kind (`true` = OpenAPI), with the [`Stamp`]
/// they were compiled from.
#[derive(Clone, Default)]
pub(crate) struct SchemaCache {
    compiled: Arc<Mutex<Entries>>,
}

type Entries = HashMap<(PathBuf, bool), (Stamp, Arc<Compiled>)>;

struct Compiled {
    schemas: Schemas,
    kind: Kind,
}

enum Kind {
    Schema(SchemaIndex),
    OpenApi(Spec),
}

/// What a file row checks: the request method, the response and its body.
pub(super) struct Exchange {
    pub method: String,
    pub path: String,
    pub status: u16,
    pub content_type: Option<String>,
    pub body: Result<Value, Diagnostic>,
}

impl Engine {
    /// Outcomes of the enabled Schema / OpenAPI rows of `rows`, in row order, read
    /// under `root` on the blocking pool; also the body parsed as JSON when there was one.
    pub(crate) async fn file_rows(
        &self,
        root: &Path,
        rows: &[Assertion],
        method: &str,
        response: &Response,
        head: Option<&[u8]>,
    ) -> Files {
        let targets: Vec<(String, bool)> = (rows.iter().filter(|a| a.enabled))
            .filter_map(|a| match &a.target {
                AssertTarget::Schema { path } => Some((path.clone(), false)),
                AssertTarget::OpenApi { path } => Some((path.clone(), true)),
                _ => None,
            })
            .collect();
        if targets.is_empty() {
            return Files::default();
        }
        let count = targets.len();
        let exchange = Exchange::of(method, response, parse_body(head));
        let (cache, root) = (self.schemas.clone(), canonical_root(root));
        let checked = self.blocking(move || {
            let outcomes = (targets.iter())
                .map(|(rel, openapi)| {
                    let start = Instant::now();
                    let outcome = cache.check(&root, rel, *openapi, &exchange);
                    (outcome, start.elapsed().as_micros() as u64)
                })
                .collect();
            (outcomes, exchange.body)
        });
        match checked.await {
            Ok((outcomes, body)) => Files {
                outcomes,
                body: Some(body),
            },
            Err(e) => Files {
                outcomes: vec![(Err(Diagnostic::new(e.code(), e.to_string())), 0); count],
                body: None,
            },
        }
    }
}

impl Exchange {
    fn of(method: &str, response: &Response, body: Result<Value, Diagnostic>) -> Exchange {
        let path = url::Url::parse(&response.url).map_or_else(|_| "/".into(), |u| u.path().into());
        let content_type = (response.headers.iter())
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.clone());
        Exchange {
            method: method.to_ascii_uppercase(),
            path,
            status: response.status,
            content_type,
            body,
        }
    }
}

impl SchemaCache {
    /// The row on file `rel` (under the canonical `root`) against `ex`.
    fn check(&self, root: &Path, rel: &str, openapi: bool, ex: &Exchange) -> Outcome {
        let compiled = self.load(root, rel, openapi)?;
        let index = match &compiled.kind {
            Kind::Schema(index) => *index,
            Kind::OpenApi(spec) => match spec.select(ex)? {
                Some(index) => index,
                None => return Ok(()),
            },
        };
        let body = ex.body.as_ref().map_err(Clone::clone)?;
        validate(&compiled.schemas, index, body)
    }

    /// The compiled file `rel`, from the cache while its [`Stamp`] is unchanged.
    fn load(&self, root: &Path, rel: &str, openapi: bool) -> Result<Arc<Compiled>, Diagnostic> {
        let mut path = root.join(rel);
        checked(root, &mut path).map_err(|e| {
            Diagnostic::new(e.code(), format!("{rel} is outside the workspace")).arg("path", rel)
        })?;
        let meta = std::fs::metadata(&path).map_err(|e| file_error(rel, &e))?;
        let stamp = (
            meta.modified().map_err(|e| file_error(rel, &e))?,
            meta.len(),
        );
        let key = (path, openapi);
        let cached = self.lock().get(&key).filter(|(s, _)| *s == stamp).cloned();
        if let Some((_, compiled)) = cached {
            return Ok(compiled);
        }
        let compiled = Arc::new(compile(root, &key.0, rel, openapi)?);
        self.lock().insert(key, (stamp, compiled.clone()));
        Ok(compiled)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Entries> {
        self.compiled.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `assert.file`: the file `rel` cannot be read, parsed or compiled.
fn file_error(rel: &str, e: &dyn std::fmt::Display) -> Diagnostic {
    Diagnostic::new("assert.file", format!("cannot use {rel}: {e}")).arg("path", rel)
}

/// Compiles the file at `path` (`rel` as written): a JSON Schema (2020-12 unless it
/// names its draft) or the response schemas of an OpenAPI 3.0 / 3.1 document.
fn compile(root: &Path, path: &Path, rel: &str, openapi: bool) -> Result<Compiled, Diagnostic> {
    let doc = read_doc(path).map_err(|e| file_error(rel, &e))?;
    let url = url::Url::from_file_path(path)
        .map_err(|()| file_error(rel, &"not a file path"))?
        .to_string();
    let mut compiler = Compiler::new();
    compiler.use_loader(Box::new(RootLoader(root.to_owned())));
    let mut schemas = Schemas::new();
    let kind = if openapi {
        let draft = openapi::draft(&doc).ok_or_else(|| {
            Diagnostic::new(
                "assert.spec_unsupported",
                format!("{rel} is not an OpenAPI 3.0 or 3.1 document"),
            )
        })?;
        let spec = openapi::compile(&mut compiler, &url, doc, draft, &mut schemas);
        Kind::OpenApi(spec.map_err(|e| file_error(rel, &e))?)
    } else {
        compiler.set_default_draft(Draft::V2020_12);
        (compiler.add_resource(&url, doc)).map_err(|e| file_error(rel, &e))?;
        let index = compiler.compile(&url, &mut schemas);
        Kind::Schema(index.map_err(|e| file_error(rel, &e))?)
    };
    Ok(Compiled { schemas, kind })
}

/// A JSON or YAML document.
fn read_doc(path: &Path) -> Result<Value, Box<dyn Error>> {
    let text = std::fs::read_to_string(path)?;
    match serde_json::from_str(&text) {
        Ok(doc) => Ok(doc),
        Err(_) => Ok(sendrook_model::from_yaml(&text)?),
    }
}

/// Loads `$ref`ed documents: only `file:` URLs under the root, never the network.
struct RootLoader(PathBuf);

impl UrlLoader for RootLoader {
    fn load(&self, url: &str) -> Result<Value, Box<dyn Error>> {
        let url = url::Url::parse(url)?;
        if url.scheme() != "file" {
            return Err(format!("{url} is not a workspace file").into());
        }
        let mut path = url.to_file_path().map_err(|()| "not a file path")?;
        checked(&self.0, &mut path)?;
        read_doc(&path)
    }
}

/// `body` against the schema `index`: at most [`MAX_ERRORS`] `"<pointer>: <message>"`
/// lines on failure.
fn validate(schemas: &Schemas, index: SchemaIndex, body: &Value) -> Outcome {
    let Err(e) = schemas.validate(body, index) else {
        return Ok(());
    };
    let mut lines = Vec::new();
    leaves(&e, &mut lines);
    Err(Diagnostic::new(
        "assert.schema_invalid",
        format!(
            "the response does not match the schema: {}",
            lines.join("; ")
        ),
    )
    .arg("errors", lines.join("\n")))
}

fn leaves(e: &ValidationError, out: &mut Vec<String>) {
    if out.len() == MAX_ERRORS {
        return;
    }
    if e.causes.is_empty() {
        out.push(format!("{}: {}", e.instance_location, e.kind));
    }
    for cause in &e.causes {
        leaves(cause, out);
    }
}
