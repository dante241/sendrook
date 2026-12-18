//! The assistant crate gains one edge, to the L3 MCP crate: `allowed()`, the
//! architecture table, the acceptance matrix, `cargo metadata`, the AR-01 text and the
//! `with_tools` constructor agree, and the assistant never reaches the MCP server crate.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use super::arch::{architecture_doc, crate_table};
use super::{allowed, cargo_metadata, normal_closure, normal_deps};

const AI: &str = "sendrook-ai";

fn ai_edges() -> BTreeSet<&'static str> {
    BTreeSet::from([
        "sendrook-engine",
        "sendrook-model",
        "sendrook-http",
        "sendrook-import",
        "sendrook-script",
        "sendrook-mcp",
    ])
}

fn owned(set: &BTreeSet<&str>) -> BTreeSet<String> {
    set.iter().map(|d| (*d).to_owned()).collect()
}

#[test]
fn ac03_a_ai_allowed_edges_include_mcp() {
    assert_eq!(allowed()[AI], ai_edges());
}

#[test]
fn ac03_a_ai_architecture_row_matches_allowed() {
    let table = crate_table(&architecture_doc());
    let (_, deps) = table
        .get(AI)
        .unwrap_or_else(|| panic!("ARCHITECTURE.md has no {AI} row"));
    assert_eq!(deps, &owned(&ai_edges()));
}

#[test]
fn ac03_a_ai_has_a_normal_dependency_on_mcp() {
    let meta = cargo_metadata(true);
    assert!(
        normal_deps(&meta, AI).contains("sendrook-mcp"),
        "{AI} has no normal dependency on sendrook-mcp"
    );
}

#[test]
fn ac03_b_acceptance_matrix_ai_row_matches() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/acceptance_m1/layering.rs");
    let src = std::fs::read_to_string(&path).expect("acceptance_m1/layering.rs");
    let start = src
        .find("fn ac23_a_layering_matrix")
        .expect("ac23_a_layering_matrix exists");
    let body = &src[start..];
    let body = &body[..body.find("\n#[test]").unwrap_or(body.len())];
    let row = regex::Regex::new(r#"\(\s*"sendrook-ai"\s*,\s*set\(\s*&\[([^\]]*)\]\s*\)"#)
        .unwrap()
        .captures(body)
        .expect("ac23_a_layering_matrix has a sendrook-ai row");
    let deps: BTreeSet<String> = regex::Regex::new(r#""([^"]+)""#)
        .unwrap()
        .captures_iter(&row[1])
        .map(|c| c[1].to_owned())
        .collect();
    assert_eq!(deps, owned(&ai_edges()));
}

#[test]
fn ac03_c_ai_never_reaches_the_mcp_server() {
    let server = "sendrook-mcp-server";
    assert!(!allowed()[AI].contains(server));
    let meta = cargo_metadata(true);
    assert!(
        !normal_deps(&meta, AI).contains(server),
        "{AI} depends directly on {server}"
    );
    let meta = cargo_metadata(false);
    assert!(
        !normal_closure(&meta, AI, &[]).contains(server),
        "{AI} reaches {server}"
    );
}

#[test]
fn ac03_c_mcp_allowed_edges_unchanged() {
    assert_eq!(
        allowed()["sendrook-mcp"],
        BTreeSet::from(["sendrook-model", "sendrook-http"])
    );
}

#[test]
fn ac03_d_ar01_lets_mcp_server_and_ai_depend_on_mcp() {
    let doc = architecture_doc();
    let ar01 = doc
        .lines()
        .find(|l| l.trim_start().starts_with('|') && l.contains("AR-01"))
        .expect("ARCHITECTURE.md has an AR-01 row");
    assert!(
        ar01.contains("`mcp-server` và `ai` (M12C) được phụ thuộc thêm `mcp` ở L3"),
        "AR-01 does not let mcp-server and ai depend on mcp: {ar01}"
    );
}

#[test]
fn ac03_e_with_tools_has_the_contract_signature() {
    use sendrook_ai::AiService;
    use sendrook_mcp::server::Tools;

    let _: fn(AiService, Arc<dyn Tools>) -> AiService = AiService::with_tools;
}

#[test]
fn ac03_e_new_still_takes_the_limits() {
    use sendrook_ai::{AiLimits, AiService};

    let _: fn(AiLimits) -> AiService = AiService::new;
}

fn ai_prod_files(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("readable dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            ai_prod_files(&path, out);
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy();
        if name.ends_with(".rs") && name != "tests.rs" && !name.ends_with("_tests.rs") {
            out.push(path);
        }
    }
}

#[test]
fn ac03_e_ai_has_no_mutable_static() {
    let src_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ai/src");
    let mut files = Vec::new();
    ai_prod_files(&src_dir, &mut files);
    assert!(!files.is_empty(), "no sources under crates/ai/src");
    let decl = regex::Regex::new(r"(?:^|[^'\w])static\s+(mut\s+)?(\w+)\s*:([^=;]*)").unwrap();
    let mutable = regex::Regex::new(
        r"\b(?:Mutex|RwLock|Atomic\w*|Cell|RefCell|UnsafeCell|HashMap|BTreeMap|Vec)\b",
    )
    .unwrap();
    let mut hits = Vec::new();
    for path in files {
        let code = super::cycles::strip_comments(&std::fs::read_to_string(&path).unwrap());
        for c in decl.captures_iter(&code) {
            if c.get(1).is_some() || mutable.is_match(&c[3]) {
                hits.push(format!("{}: {}", path.display(), &c[2]));
            }
        }
        if code.contains("thread_local!") {
            hits.push(format!("{}: thread_local!", path.display()));
        }
    }
    assert!(hits.is_empty(), "mutable statics in crates/ai: {hits:#?}");
}

#[test]
fn ac03_e_call_cx_carries_an_origin() {
    use sendrook_mcp::server::CallCx;

    let cx = CallCx {
        client: "Sendrook Assistant".to_owned(),
        cancel: tokio_util::sync::CancellationToken::new(),
        origin: Some("main-1".into()),
    };
    assert_eq!(cx.origin.as_deref(), Some("main-1"));
    assert_eq!(cx.client, "Sendrook Assistant");
}
