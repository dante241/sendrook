//! `{{template}}` tokenizing, analysis and interpolation (pure: no IO, clock or RNG).
//!
//! The engine supplies dynamic values, `process.env` and chained responses through
//! [`TemplateValues`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};

use sendrook_model::{Diagnostic, Request, TemplateIssue, VarScopes, Variables};

/// `{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicVar {
    Uuid,
    Timestamp,
    RandomInt,
}

/// When a chained request is (re)sent before its response is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResendPolicy {
    Never,
    Missing,
    Expired { minutes: u32 },
}

/// What a `response(...)` expression reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    Status,
    Header(String),
    Body,
    /// Full JSONPath; `.body.a.b` → `"$.a.b"`.
    BodyPath(String),
}

/// One `{{response("<ref>"[, "<resend>"]).<sel>}}` reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseExpr {
    /// Normalized text inside `{{ }}`; key of [`TemplateValues::responses`].
    pub key: String,
    pub target: String,
    pub resend: ResendPolicy,
    pub selector: Selector,
}

/// The engine's answer for one [`ResponseExpr`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainValue {
    Value(String),
    Missing(Diagnostic),
}

/// Values the engine provides to [`resolve`].
pub struct TemplateValues<'a> {
    /// `None` = preview: dynamic tokens stay literal.
    pub dynamic: Option<&'a mut dyn FnMut(DynamicVar) -> String>,
    pub process_env: &'a Variables,
    pub responses: &'a BTreeMap<String, ChainValue>,
}

/// Inputs a request needs beyond its variable scopes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct References {
    pub process_env: BTreeSet<String>,
    pub responses: Vec<ResponseExpr>,
    pub prompts: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateResolution {
    pub request: Request,
    pub issues: Vec<TemplateIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Variable,
    Dynamic,
    Env,
    Response,
    Invalid,
}

/// One `{{...}}` span; `start..end` in UTF-8 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub name: String,
    pub start: u32,
    pub end: u32,
}

/// Splits `text` into template tokens.
pub fn tokenize(_text: &str) -> Vec<Token> {
    Vec::new()
}

/// Interpolates every template field of `request`.
pub fn resolve(
    request: &Request,
    _scopes: &VarScopes,
    _values: &mut TemplateValues,
) -> TemplateResolution {
    TemplateResolution {
        request: request.clone(),
        issues: Vec::new(),
    }
}

/// Static warnings of `request` (no dynamic values, no responses).
pub fn analyze(_request: &Request, _scopes: &VarScopes) -> Vec<TemplateIssue> {
    Vec::new()
}

/// What the engine must supply before resolving `request`.
pub fn references(_request: &Request, _scopes: &VarScopes) -> References {
    References::default()
}
