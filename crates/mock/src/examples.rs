//! Saved examples a mock replays.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use sendrook_model::{
    Diagnostic, Example, Id, Item, KeyValue, MOCK_EXAMPLE_LIMIT, Request, Workspace,
};
use sendrook_spec::link;
use sendrook_spec::mock::MockExample;
use sendrook_spec::mock::route::request_template;

use sendrook_engine::examples::body_file;
use sendrook_engine::{EngineError, sensitive};

/// Header names the transport sets on its own; a request row of one of them is no
/// constraint on what a client sends.
const AUTO_HEADERS: [&str; 6] = [
    "host",
    "user-agent",
    "accept",
    "accept-encoding",
    "content-length",
    "content-type",
];

/// Saved examples of collection `collection`, or of every collection linked to spec
/// `spec`, with a `mock.example_skipped` warning for each one left out.
pub(crate) fn collect(
    ws: &Workspace,
    root: &Path,
    spec: Option<&str>,
    collection: Option<&Id>,
) -> Result<(Vec<MockExample>, Vec<Diagnostic>), EngineError> {
    let collections: Vec<_> = match (collection, spec) {
        (Some(id), _) => vec![
            ws.collections
                .iter()
                .find(|c| c.id == *id)
                .ok_or(EngineError::NotFound(*id))?,
        ],
        (None, Some(path)) => (ws.collections.iter())
            .filter(|c| link::collection_link(c).is_some_and(|l| l.spec == path))
            .collect(),
        (None, None) => vec![],
    };
    let mut found = Vec::new();
    let mut warnings = Vec::new();
    for c in collections {
        walk(ws, root, &c.items, &mut found, &mut warnings);
    }
    Ok((found, warnings))
}

/// Examples of the requests in `items`, in tree order; a request's examples by name.
fn walk(
    ws: &Workspace,
    root: &Path,
    items: &[Item],
    found: &mut Vec<MockExample>,
    warnings: &mut Vec<Diagnostic>,
) {
    for item in items {
        let req = match item {
            Item::Folder(f) => {
                walk(ws, root, &f.items, found, warnings);
                continue;
            }
            Item::Request(r) => r,
        };
        let mut saved: Vec<&Example> = (ws.examples.values())
            .filter(|e| e.request_id == req.id && !generated(e))
            .collect();
        saved.sort_by(|a, b| a.name.cmp(&b.name));
        for e in saved {
            match body(root, e) {
                Ok(body) => found.push(mock_example(req, e, body)),
                Err(reason) => warnings.push(skipped(&e.name, reason)),
            }
        }
    }
}

/// Whether spec sync drew `e` from the spec (`extra.openapi.generated`); the spec
/// serves those itself.
fn generated(e: &Example) -> bool {
    e.extra
        .get("openapi")
        .and_then(|o| o.get("generated"))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

/// The body bytes of `e`, or the Fluent reason key it is skipped for. The file is
/// resolved by `body_file`, so a path outside the workspace (symlinks included) or a
/// non-regular file is `unreadable`; at most `MOCK_EXAMPLE_LIMIT + 1` bytes are read.
fn body(root: &Path, e: &Example) -> Result<Vec<u8>, &'static str> {
    let path = body_file(root, e).map_err(|_| "unreadable")?;
    let mut bytes = Vec::new();
    File::open(&path)
        .and_then(|f| f.take(MOCK_EXAMPLE_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|_| "unreadable")?;
    if bytes.len() as u64 > MOCK_EXAMPLE_LIMIT {
        return Err("too_large");
    }
    Ok(bytes)
}

fn mock_example(req: &Request, e: &Example, body: Vec<u8>) -> MockExample {
    let literal = |kv: &&KeyValue| kv.enabled && !kv.value.contains("{{");
    let pairs = |kv: &KeyValue| (kv.key.clone(), kv.value.clone());
    let named = |list: &[&str], key: &str| list.iter().any(|n| n.eq_ignore_ascii_case(key));
    MockExample {
        name: e.name.clone(),
        method: req.method.clone(),
        template: request_template(&req.url),
        query: req.params.iter().filter(literal).map(pairs).collect(),
        headers: (req.headers.iter())
            .filter(literal)
            .filter(|h| !named(&AUTO_HEADERS, &h.key) && !named(&sensitive::HEADERS, &h.key))
            .map(pairs)
            .collect(),
        operation: link::request_link(req).map(|l| l.operation),
        status: e.response.status,
        response_headers: e.response.headers.clone(),
        body,
    }
}

fn skipped(name: &str, reason: &str) -> Diagnostic {
    let why = match reason {
        "too_large" => "its body is over 16 MiB",
        _ => "its body file cannot be read",
    };
    Diagnostic::new(
        "mock.example_skipped",
        format!("Example {name} was skipped: {why}"),
    )
    .arg("name", name)
    .arg("reason", reason)
}
