//! Named back-edges between engine modules are gone; the largest module cycle group is pinned.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use regex::Regex;

/// Module pairs `(from, to)` that must not be linked; a missing module means a missing edge.
const BACK_EDGES: &[(&str, &str)] = &[
    ("assertions", "send"),
    ("history", "send"),
    ("history", "monitor"),
    ("monitor", "history"),
];

/// Outgoing edges of `session` measured on the base; the set may shrink, never grow.
const SESSION_EDGES: &[&str] = &[
    "auth",
    "chain",
    "console",
    "console_redact",
    "cookies",
    "drafts",
    "graphql",
    "grpc",
    "history",
    "history_mask",
    "mcp",
    "scripts",
    "send",
    "vars",
];

/// Size of the largest strongly connected module group; may only be lowered.
// Measured after the helper move: 24 (monitor and report left the group, run joined).
const PIN_LARGEST_SCC: usize = 24;

type Graph = BTreeMap<String, BTreeSet<String>>;

fn engine_src() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    out.sort();
    out
}

/// Blanks comments and the contents of string/char literals, keeping line breaks.
pub(crate) fn strip_comments(src: &str) -> String {
    scrub(src, true)
}

/// Blanks comments only, keeping string/char literals and line breaks; a `//` inside a
/// string literal is not a comment.
pub(crate) fn strip_comments_keep_strings(src: &str) -> String {
    scrub(src, false)
}

fn scrub(src: &str, blank_literals: bool) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let blank = |ch: char| if ch == '\n' { '\n' } else { ' ' };
    let lit = |ch: char| if blank_literals { blank(ch) } else { ch };
    let mut i = 0;
    while i < c.len() {
        if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            let mut depth = 0usize;
            while i < c.len() {
                if c[i] == '/' && c.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if c[i] == '*' && c.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(c[i]));
                    i += 1;
                }
            }
        } else if c[i] == 'r'
            && (c.get(i + 1) == Some(&'"') || c.get(i + 1) == Some(&'#'))
            && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_'))
        {
            let mut j = i + 1;
            let mut hashes = 0;
            while c.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if c.get(j) != Some(&'"') {
                out.push(c[i]);
                i += 1;
                continue;
            }
            for &ch in &c[i..=j] {
                out.push(lit(ch));
            }
            i = j + 1;
            while i < c.len() {
                if c[i] == '"' && (1..=hashes).all(|k| c.get(i + k) == Some(&'#')) {
                    for &ch in &c[i..=i + hashes] {
                        out.push(lit(ch));
                    }
                    i += hashes + 1;
                    break;
                }
                out.push(lit(c[i]));
                i += 1;
            }
        } else if c[i] == '"' {
            out.push(lit(c[i]));
            i += 1;
            while i < c.len() && c[i] != '"' {
                if c[i] == '\\' {
                    out.push(lit(c[i]));
                    i += 1;
                }
                if i < c.len() {
                    out.push(lit(c[i]));
                    i += 1;
                }
            }
            if i < c.len() {
                out.push(lit(c[i]));
            }
            i += 1;
        } else if c[i] == '\'' && (c.get(i + 1) == Some(&'\\') || c.get(i + 2) == Some(&'\'')) {
            out.push(lit(c[i]));
            i += 1;
            while i < c.len() && c[i] != '\'' {
                if c[i] == '\\' {
                    out.push(lit(c[i]));
                    i += 1;
                }
                if i < c.len() {
                    out.push(if blank_literals { ' ' } else { c[i] });
                    i += 1;
                }
            }
            if i < c.len() {
                out.push(lit(c[i]));
            }
            i += 1;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

/// Drops every item gated by `#[cfg(test)]` (a `mod x;` declaration or a braced block).
fn strip_test_items(src: &str) -> String {
    let attr = Regex::new(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]").unwrap();
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut pos = 0;
    while let Some(m) = attr.find_at(src, pos) {
        out.push_str(&src[pos..m.start()]);
        let mut i = m.end();
        let mut depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        i += 1;
                        break;
                    }
                }
                b';' if depth == 0 => {
                    i += 1;
                    break;
                }
                _ => {}
            }
            i += 1;
        }
        pos = i.min(bytes.len());
    }
    out.push_str(&src[pos..]);
    out
}

/// First identifier of each top-level entry of a `{ .. }` use group starting at `open`.
fn group_heads(text: &str, open: usize) -> Vec<String> {
    let mut heads = Vec::new();
    let mut depth = 0usize;
    let mut entry = String::new();
    for ch in text[open..].chars() {
        match ch {
            '{' => {
                depth += 1;
                if depth > 1 {
                    entry.push(ch);
                }
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    heads.push(std::mem::take(&mut entry));
                    break;
                }
                entry.push(ch);
            }
            ',' if depth == 1 => heads.push(std::mem::take(&mut entry)),
            _ => entry.push(ch),
        }
    }
    heads
        .iter()
        .filter_map(|e| {
            let e = e.trim_start();
            let end = e
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(e.len());
            (end > 0).then(|| e[..end].to_string())
        })
        .collect()
}

/// Top-level module graph of the engine built from production code: an edge `a -> b`
/// for each `crate::b` (or `crate::{b, ..}`) reference in module `a`; `super::` stays
/// inside the parent module unless it climbs to the crate root.
fn module_graph(src_dir: &Path) -> Graph {
    let test_decl = Regex::new(
        r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]\s*(?:#\s*\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;",
    )
    .unwrap();
    let crate_ref = Regex::new(r"\bcrate\s*::\s*(\{|\w+)").unwrap();
    let super_ref = Regex::new(r"\b((?:super\s*::\s*)+)(\{|\w+)").unwrap();
    let skipped_roots = ["lib", "error", "main", "bin"];

    let files: Vec<(PathBuf, String)> = rust_files(src_dir)
        .into_iter()
        .map(|p| {
            let text = strip_comments(&std::fs::read_to_string(&p).unwrap());
            (p, text)
        })
        .collect();

    let mut excluded: Vec<PathBuf> = Vec::new();
    for (path, text) in &files {
        let stem = path.file_stem().unwrap().to_string_lossy().to_string();
        let dir = path.parent().unwrap();
        let child_dir = if ["mod", "lib", "main"].contains(&stem.as_str()) {
            dir.to_path_buf()
        } else {
            dir.join(&stem)
        };
        for cap in test_decl.captures_iter(text) {
            excluded.push(child_dir.join(format!("{}.rs", &cap[1])));
            excluded.push(child_dir.join(&cap[1]));
        }
    }

    let module_of = |path: &Path| -> Option<(String, usize, Vec<String>)> {
        let rel = path.strip_prefix(src_dir).ok()?;
        let parts: Vec<String> = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();
        let top = parts[0].trim_end_matches(".rs").to_string();
        let depth = if parts.last().is_some_and(|l| l == "mod.rs") {
            parts.len() - 1
        } else {
            parts.len()
        };
        Some((top, depth, parts))
    };

    let mut graph = Graph::new();
    for (path, _) in &files {
        if let Some((top, _, _)) = module_of(path)
            && !skipped_roots.contains(&top.as_str())
        {
            graph.entry(top).or_default();
        }
    }
    let nodes: BTreeSet<String> = graph.keys().cloned().collect();

    for (path, text) in &files {
        let Some((top, depth, parts)) = module_of(path) else {
            continue;
        };
        if skipped_roots.contains(&top.as_str())
            || parts.iter().any(|p| p == "tests.rs" || p == "tests")
            || excluded.iter().any(|e| path.starts_with(e))
        {
            continue;
        }
        let text = strip_test_items(text);
        let mut targets: Vec<String> = Vec::new();
        let mut collect = |m: regex::Match<'_>| {
            if m.as_str() == "{" {
                targets.extend(group_heads(&text, m.start()));
            } else {
                targets.push(m.as_str().to_string());
            }
        };
        for cap in crate_ref.captures_iter(&text) {
            collect(cap.get(1).unwrap());
        }
        for cap in super_ref.captures_iter(&text) {
            if cap[1].matches("super").count() >= depth {
                collect(cap.get(2).unwrap());
            }
        }
        let edges = graph.entry(top.clone()).or_default();
        for t in targets {
            if t != top && nodes.contains(&t) && !skipped_roots.contains(&t.as_str()) {
                edges.insert(t);
            }
        }
    }
    graph
}

fn back_edges(graph: &Graph, pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .filter(|(a, b)| graph.get(*a).is_some_and(|s| s.contains(*b)))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Largest strongly connected component (Tarjan), sorted by name.
fn largest_scc(graph: &Graph) -> Vec<String> {
    struct Tarjan<'g> {
        graph: &'g Graph,
        index: BTreeMap<&'g str, usize>,
        low: BTreeMap<&'g str, usize>,
        stack: Vec<&'g str>,
        on_stack: BTreeSet<&'g str>,
        next: usize,
        best: Vec<String>,
    }
    impl<'g> Tarjan<'g> {
        fn visit(&mut self, v: &'g str) {
            self.index.insert(v, self.next);
            self.low.insert(v, self.next);
            self.next += 1;
            self.stack.push(v);
            self.on_stack.insert(v);
            if let Some(out) = self.graph.get(v) {
                for w in out {
                    let w = w.as_str();
                    if !self.index.contains_key(w) {
                        self.visit(w);
                        let lw = self.low[w];
                        let lv = self.low.get_mut(v).unwrap();
                        *lv = (*lv).min(lw);
                    } else if self.on_stack.contains(w) {
                        let iw = self.index[w];
                        let lv = self.low.get_mut(v).unwrap();
                        *lv = (*lv).min(iw);
                    }
                }
            }
            if self.low[v] == self.index[v] {
                let mut comp = Vec::new();
                while let Some(w) = self.stack.pop() {
                    self.on_stack.remove(w);
                    comp.push(w.to_string());
                    if w == v {
                        break;
                    }
                }
                if comp.len() > self.best.len() {
                    comp.sort();
                    self.best = comp;
                }
            }
        }
    }
    let mut t = Tarjan {
        graph,
        index: BTreeMap::new(),
        low: BTreeMap::new(),
        stack: Vec::new(),
        on_stack: BTreeSet::new(),
        next: 0,
        best: Vec::new(),
    };
    for v in graph.keys() {
        if !t.index.contains_key(v.as_str()) {
            t.visit(v);
        }
    }
    t.best
}

fn read_clean(path: &Path) -> String {
    strip_comments(&std::fs::read_to_string(path).unwrap())
}

#[test]
fn ac05_a_named_back_edges_are_gone() {
    let graph = module_graph(&engine_src());
    let found = back_edges(&graph, BACK_EDGES);
    assert!(
        found.is_empty(),
        "engine still has named back-edges: {found:?}"
    );
}

#[test]
fn ac05_a_session_edges_did_not_grow() {
    let graph = module_graph(&engine_src());
    let base: BTreeSet<&str> = SESSION_EDGES.iter().copied().collect();
    let grown: Vec<&String> = graph
        .get("session")
        .map(|out| out.iter().filter(|m| !base.contains(m.as_str())).collect())
        .unwrap_or_default();
    assert!(grown.is_empty(), "session gained edges: {grown:?}");
}

#[test]
fn ac05_a_largest_cycle_group_only_shrinks() {
    let graph = module_graph(&engine_src());
    let scc = largest_scc(&graph);
    assert!(
        scc.len() <= PIN_LARGEST_SCC,
        "largest module cycle group has {} modules (pin {PIN_LARGEST_SCC}): {scc:?}",
        scc.len()
    );
}

#[test]
fn ac05_b_scanner_reports_a_tampered_back_edge() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path();
    std::fs::create_dir_all(src.join("history")).unwrap();
    let write = |rel: &str, body: &str| std::fs::write(src.join(rel), body).unwrap();
    write(
        "lib.rs",
        "mod chain;\nmod history;\nmod monitor;\nmod send;\nmod vars;\nuse crate::send::parent_of;\n",
    );
    write("send.rs", "use crate::history::x;\npub fn parent_of() {}\n");
    write("vars.rs", "pub fn ancestry() {}\n");
    write("chain.rs", "pub fn step() {}\n");
    write("monitor.rs", "pub fn x() {}\n");
    let history = "mod runs;\nuse crate::vars::ancestry;\npub fn x() {}\n\
         // crate::send::parent_of in a comment is no edge\n\
         #[cfg(test)]\nmod tests {\n    use crate::monitor::x;\n}\n";
    write("history.rs", history);
    write(
        "history/runs.rs",
        "use super::x;\nuse crate::{chain, vars::ancestry};\n",
    );

    let clean = module_graph(src);
    assert_eq!(
        clean.get("history").cloned().unwrap_or_default(),
        BTreeSet::from(["chain".to_string(), "vars".to_string()]),
        "history edges: grouped and nested imports count; comments, test blocks and super:: do not"
    );
    assert!(back_edges(&clean, BACK_EDGES).is_empty());
    assert!(!clean.contains_key("lib"), "lib.rs is not a module node");

    write(
        "history.rs",
        &format!("{history}pub fn y() {{ crate::send::parent_of(); }}\n"),
    );
    let tampered = module_graph(src);
    assert_eq!(
        back_edges(&tampered, BACK_EDGES),
        vec![("history".to_string(), "send".to_string())]
    );
}

#[test]
fn ac05_b_ratchet_rejects_a_grown_cycle_group() {
    let mut graph = module_graph(&engine_src());
    let group = largest_scc(&graph);
    let members: BTreeSet<&String> = group.iter().collect();
    let (member, outsider) = group
        .iter()
        .find_map(|m| {
            graph[m]
                .iter()
                .find(|w| !members.contains(w))
                .map(|w| (m.clone(), w.clone()))
        })
        .expect("the largest group reaches a module outside it");
    graph.get_mut(&outsider).unwrap().insert(member);

    let grown = largest_scc(&graph);
    assert_eq!(grown.len(), group.len() + 1);
    assert!(
        grown.len() > PIN_LARGEST_SCC,
        "the ratchet must reject a group of {} modules (pin {PIN_LARGEST_SCC})",
        grown.len()
    );
}

#[test]
fn ac05_c_helpers_left_send_and_the_run_store_is_private() {
    use sendrook_engine::{Engine, EngineError};
    use sendrook_model::RunRecord;
    use std::future::Future;

    // Compiles only while `Engine::record_run_record` has the contract signature.
    fn record<'a, F>(_: fn(&'a Engine, RunRecord, u64) -> F)
    where
        F: Future<Output = Result<Option<u32>, EngineError>> + 'a,
    {
    }
    record(Engine::record_run_record);

    let src = engine_src();
    let helpers = Regex::new(r"\bfn\s+(canonical_root|checked|real_path|parent_of)\b").unwrap();
    let send_files: Vec<PathBuf> = rust_files(&src)
        .into_iter()
        .filter(|p| p == &src.join("send.rs") || p.starts_with(src.join("send")))
        .collect();
    for path in &send_files {
        let left: Vec<String> = helpers
            .captures_iter(&read_clean(path))
            .map(|c| c[1].to_string())
            .collect();
        assert!(left.is_empty(), "{} still defines {left:?}", path.display());
    }

    let insert = Regex::new(r"\bfn\s+insert_monitor_run\b").unwrap();
    let run_store = Regex::new(r"\bfn\s+run_store\b").unwrap();
    let runs = src.join("history").join("runs.rs");
    let mut run_store_files = Vec::new();
    for path in rust_files(&src) {
        let text = read_clean(&path);
        assert!(
            !insert.is_match(&text),
            "{} still defines insert_monitor_run",
            path.display()
        );
        if run_store.is_match(&text) {
            run_store_files.push(path);
        }
    }
    assert_eq!(
        run_store_files,
        vec![runs.clone()],
        "run_store is defined only in history/runs.rs"
    );

    let runs_text = read_clean(&runs);
    let public_store =
        Regex::new(r"\bpub\b\s*(?:\([^)]*\))?\s*(?:const\s+)?(?:async\s+)?fn\s+run_store\b")
            .unwrap();
    assert!(
        !public_store.is_match(&runs_text),
        "run_store must not be pub"
    );
    let record_fn = Regex::new(r"\bpub\s+async\s+fn\s+record_run_record\b").unwrap();
    assert!(
        record_fn.is_match(&runs_text),
        "history/runs.rs defines pub async fn record_run_record"
    );
}
