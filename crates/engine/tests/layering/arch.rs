//! The root `ARCHITECTURE.md` crate table, the `LAYERS` map and `allowed()` describe the same
//! dependency graph, and every edge points inward.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::{allowed, cargo_metadata, normal_deps, tampered, violations};

/// Layer of each workspace crate, as written in the "Lớp" column of the architecture table.
pub(super) const LAYERS: &[(&str, &str)] = &[
    ("sendrook-model", "L0"),
    ("sendrook-template", "L1"),
    ("sendrook-auth", "L1"),
    ("sendrook-import", "L1"),
    ("sendrook-spec", "L1"),
    ("sendrook-i18n", "L1"),
    ("sendrook-soap", "L1"),
    ("sendrook-http", "L2"),
    ("sendrook-storage", "L2"),
    ("sendrook-workspace", "L2"),
    ("sendrook-script", "L2"),
    ("sendrook-git", "L2"),
    ("sendrook-plugin", "L2"),
    ("sendrook-process", "L2"),
    ("sendrook-grpc", "L3"),
    ("sendrook-mcp", "L3"),
    ("sendrook-proto-mqtt", "L3"),
    ("sendrook-engine", "L4"),
    ("sendrook-ai", "L5"),
    ("sendrook-load", "L5"),
    ("sendrook-mock", "L5"),
    ("sendrook-monitor", "L5"),
    ("sendrook-report", "L5"),
    ("sendrook-mcp-server", "L5"),
    ("sendrook-platform", "L6a"),
    ("sendrook-cli", "L6b"),
    ("sendrook-app", "L6b"),
    ("sendrook-test-support", "dev"),
];

const TABLE_HEADING: &str = "## Crate → được phép phụ thuộc";
const TABLE_HEADER: &str = "| Crate | Lớp | Được phép phụ thuộc |";

/// Crates no L3 protocol crate may depend on, besides the other L3 crates.
const FORBIDDEN_FOR_L3: &[&str] = &["sendrook-engine", "sendrook-storage"];

fn rank(layer: &str) -> u8 {
    match layer {
        "L0" => 0,
        "L1" => 1,
        "L2" => 2,
        "L3" => 3,
        "L4" => 4,
        "L5" => 5,
        "L6a" => 6,
        "L6b" => 7,
        "dev" => 8,
        other => panic!("unknown layer `{other}`"),
    }
}

fn layers() -> BTreeMap<&'static str, &'static str> {
    LAYERS.iter().copied().collect()
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(super) fn architecture_doc() -> String {
    let path = repo_root().join("ARCHITECTURE.md");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} must exist at the repo root: {e}", path.display()))
}

/// One parsed row of the crate table: layer and allowed `sendrook-*` dependencies.
pub(super) type Table = BTreeMap<String, (String, BTreeSet<String>)>;

fn cell(raw: &str) -> String {
    raw.trim().trim_matches('`').trim().to_owned()
}

/// Rows of the `| Crate | Lớp | Được phép phụ thuộc |` table under [`TABLE_HEADING`].
pub(super) fn crate_table(doc: &str) -> Table {
    let mut lines = doc.lines().skip_while(|l| l.trim() != TABLE_HEADING);
    assert!(
        lines.next().is_some(),
        "ARCHITECTURE.md has no `{TABLE_HEADING}` section"
    );
    let section: Vec<&str> = lines.take_while(|l| !l.starts_with("## ")).collect();
    let header = section
        .iter()
        .position(|l| l.trim() == TABLE_HEADER)
        .unwrap_or_else(|| panic!("`{TABLE_HEADING}` has no `{TABLE_HEADER}` table"));

    let mut table = Table::new();
    for line in section[header + 2..]
        .iter()
        .map(|l| l.trim())
        .take_while(|l| l.starts_with('|'))
    {
        let cells: Vec<&str> = line.trim_matches('|').split('|').collect();
        assert_eq!(cells.len(), 3, "table row needs three cells: {line}");
        let deps = cell(cells[2]);
        let deps = if deps == "—" {
            BTreeSet::new()
        } else {
            deps.split(", ").map(cell).collect()
        };
        let name = cell(cells[0]);
        let previous = table.insert(name.clone(), (cell(cells[1]), deps));
        assert!(previous.is_none(), "{name}: duplicated row");
    }
    table
}

/// Crates whose table row differs from `allowed()` (missing, extra, or other deps).
fn table_mismatches(table: &Table) -> BTreeSet<String> {
    let allowed = allowed();
    let mut names: BTreeSet<String> = table.keys().cloned().collect();
    names.extend(allowed.keys().map(|n| (*n).to_owned()));
    names
        .into_iter()
        .filter(|name| {
            let from_table = table.get(name).map(|(_, deps)| deps);
            let from_code: Option<BTreeSet<String>> = allowed
                .get(name.as_str())
                .map(|deps| deps.iter().map(|d| (*d).to_owned()).collect());
            from_table != from_code.as_ref()
        })
        .collect()
}

/// Normal `sendrook-*` dependencies of L3 crates that point at another L3 crate,
/// the engine or storage.
fn l3_violations(packages: &[serde_json::Value]) -> Vec<String> {
    let layers = layers();
    let is_l3 = |name: &str| layers.get(name) == Some(&"L3");
    let mut found = Vec::new();
    for pkg in packages {
        let name = pkg["name"].as_str().expect("package name");
        if !is_l3(name) {
            continue;
        }
        for dep in pkg["dependencies"].as_array().expect("dependencies array") {
            if !dep["kind"].is_null() {
                continue;
            }
            let dep_name = dep["name"].as_str().expect("dependency name");
            if is_l3(dep_name) || FORBIDDEN_FOR_L3.contains(&dep_name) {
                found.push(format!("{name} -> {dep_name}"));
            }
        }
    }
    found
}

#[test]
fn ac01_a_architecture_doc_is_at_the_repo_root_and_gone_from_planning() {
    let root = repo_root();
    assert!(
        root.join("ARCHITECTURE.md").is_file(),
        "ARCHITECTURE.md missing at the repo root"
    );
    assert!(
        !root
            .join("agents/planning/sendrook/ARCHITECTURE.md")
            .exists(),
        "agents/planning/sendrook/ARCHITECTURE.md must not exist any more"
    );
}

#[test]
fn ac01_b_crate_table_equals_allowed() {
    let table = crate_table(&architecture_doc());
    let mismatches = table_mismatches(&table);
    assert!(
        mismatches.is_empty(),
        "ARCHITECTURE.md crate table differs from allowed() for: {mismatches:?}"
    );
}

#[test]
fn ac01_b_a_dropped_row_or_extra_dep_names_the_crate() {
    let table = crate_table(&architecture_doc());

    let mut dropped = table.clone();
    dropped.remove("sendrook-http");
    assert_eq!(
        table_mismatches(&dropped),
        BTreeSet::from(["sendrook-http".to_owned()])
    );

    let mut extra = table;
    extra
        .get_mut("sendrook-grpc")
        .expect("sendrook-grpc row")
        .1
        .insert("sendrook-mcp".to_owned());
    assert_eq!(
        table_mismatches(&extra),
        BTreeSet::from(["sendrook-grpc".to_owned()])
    );
}

#[test]
fn ac01_c_every_workspace_member_is_in_allowed() {
    let meta = cargo_metadata(true);
    let allowed = allowed();
    let missing: Vec<&str> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .map(|p| p["name"].as_str().expect("package name"))
        .filter(|name| !allowed.contains_key(name))
        .collect();
    assert!(missing.is_empty(), "not in allowed(): {missing:?}");
}

#[test]
fn ac01_d_layers_match_the_table_and_edges_point_inward() {
    let layers = layers();
    assert_eq!(LAYERS.len(), layers.len(), "LAYERS has a duplicated crate");
    let allowed = allowed();
    assert_eq!(
        layers.keys().collect::<BTreeSet<_>>(),
        allowed.keys().collect::<BTreeSet<_>>(),
        "LAYERS and allowed() list different crates"
    );
    assert_eq!(layers["sendrook-soap"], "L1");

    let table = crate_table(&architecture_doc());
    for (name, layer) in &layers {
        let row = table
            .get(*name)
            .unwrap_or_else(|| panic!("{name}: no row in the table"));
        assert_eq!(row.0, *layer, "{name}: table layer differs from LAYERS");
    }

    for (name, deps) in &allowed {
        let from = rank(layers[name]);
        for dep in deps {
            let to = rank(layers[dep]);
            assert!(to <= from, "{name} -> {dep} points outward");
            if to == from {
                assert!(
                    matches!(layers[name], "L1" | "L2"),
                    "{name} -> {dep}: same-layer edge outside L1/L2"
                );
            }
        }
    }
}

#[test]
fn ac01_e_l3_crates_reach_no_other_l3_engine_or_storage() {
    let meta = cargo_metadata(true);
    let packages = meta["packages"].as_array().expect("packages array");
    let found = l3_violations(packages);
    assert!(found.is_empty(), "L3 violations: {found:?}");

    let tampered = tampered(packages, "sendrook-grpc", "sendrook-mcp");
    assert!(!l3_violations(&tampered).is_empty());
    assert!(!violations(&tampered).is_empty());
}

#[test]
fn ac01_f_app_and_cli_depend_on_engine_model_platform_and_features_only() {
    let meta = cargo_metadata(true);
    let layers = layers();
    for root in ["sendrook-app", "sendrook-cli"] {
        let outside: Vec<&str> = normal_deps(&meta, root)
            .into_iter()
            .filter(|d| d.starts_with("sendrook-"))
            .filter(|d| {
                !matches!(
                    *d,
                    "sendrook-engine" | "sendrook-model" | "sendrook-platform"
                ) && layers.get(d) != Some(&"L5")
            })
            .collect();
        assert!(outside.is_empty(), "{root} depends on {outside:?}");
    }
}

#[test]
fn ac01_d_test_support_is_only_a_dev_dependency() {
    let meta = cargo_metadata(true);
    let misuse: Vec<String> = meta["packages"]
        .as_array()
        .expect("packages array")
        .iter()
        .flat_map(|p| {
            let name = p["name"].as_str().expect("package name");
            p["dependencies"]
                .as_array()
                .expect("dependencies array")
                .iter()
                .filter(|d| d["name"] == "sendrook-test-support" && d["kind"] != "dev")
                .map(move |d| format!("{name} -> sendrook-test-support ({})", d["kind"]))
        })
        .collect();
    assert!(misuse.is_empty(), "non-dev uses: {misuse:?}");
}

// ---- the rewritten rules and sections are in ARCHITECTURE.md ----

const REQUIRED_TEXT: &[&str] = &[
    "Phụ thuộc chỉ đi vào trong. Các crate L3 không phụ thuộc lẫn nhau, cũng không phụ thuộc engine hay storage.",
    "app và cli được phụ thuộc engine, các crate L5 chúng dùng, và `platform`. Không còn giới hạn \"chỉ engine\".",
    "Các port `SecretStore`, `HistoryStore`, `DataDirFs` nằm ở `storage`. Keychain theo từng OS và age fallback nằm ở crate `platform`. Engine không còn default secret store; app và cli tự dựng rồi truyền vào.",
];

#[test]
fn ac01_g_architecture_doc_holds_the_new_rules_and_sections() {
    let doc = architecture_doc();
    for text in REQUIRED_TEXT {
        assert!(doc.contains(text), "ARCHITECTURE.md lacks: {text}");
    }
    let lines: Vec<&str> = doc.lines().map(str::trim).collect();
    for heading in ["## Seam platform", TABLE_HEADING] {
        assert!(
            lines.contains(&heading),
            "ARCHITECTURE.md lacks `{heading}`"
        );
    }
    for rule in ["AR-06", "AR-07", "AR-08"] {
        let row = format!("| {rule} |");
        assert!(
            lines.iter().any(|l| l.starts_with(&row)),
            "ARCHITECTURE.md lacks the `{row}` row"
        );
    }
}

// ---- no living doc points at the old path or keeps the interim sentence ----

const OLD_PATH: &str = "agents/planning/sendrook/ARCHITECTURE.md";

/// Every file under `dir`, recursively.
fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// `(path, line)` of every line of a text file that contains `needle`.
fn hits(path: &Path, needle: &str, skip: impl Fn(&str) -> bool) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new(); // binary file
    };
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.contains(needle) && !skip(l))
        .map(|(i, _)| format!("{}:{}", path.display(), i + 1))
        .collect()
}

/// The `## [Unreleased]` section of the changelog.
fn unreleased_changelog(root: &Path) -> String {
    let text = std::fs::read_to_string(root.join("CHANGELOG.md")).expect("CHANGELOG.md");
    text.lines()
        .skip_while(|l| !l.starts_with("## [Unreleased]"))
        .enumerate()
        .take_while(|(i, l)| *i == 0 || !l.starts_with("## ["))
        .map(|(_, l)| format!("{l}\n"))
        .collect()
}

#[test]
fn ac01_h_interim_sentence_is_gone() {
    let root = repo_root();
    let found: Vec<String> = [
        ".omp/rules/architecture-index.md",
        ".omp/skills/sendrook-architecture/SKILL.md",
    ]
    .iter()
    .flat_map(|f| hits(&root.join(f), "while it is not there yet", |_| false))
    .collect();
    assert!(found.is_empty(), "interim sentence still in: {found:?}");
}

#[test]
fn ac01_h_no_living_doc_points_at_the_old_architecture_path() {
    let root = repo_root();
    let mut files: Vec<PathBuf> = [
        "README.md",
        "agents/DECISIONS.md",
        "agents/planning/sendrook/ROADMAP.md",
        "agents/planning/sendrook/REQUIREMENTS.md",
        "agents/planning/sendrook/STATE.md",
    ]
    .iter()
    .map(|f| root.join(f))
    .collect();
    files_under(&root.join("docs"), &mut files);
    files_under(&root.join(".omp"), &mut files);

    let mut found: Vec<String> = files
        .iter()
        .flat_map(|f| hits(f, OLD_PATH, |_| false))
        .collect();
    // Dated Key Decisions rows of PROJECT.md are user decision history, kept verbatim.
    found.extend(hits(
        &root.join("agents/planning/sendrook/PROJECT.md"),
        OLD_PATH,
        |l| l.trim_start().starts_with("| 20"),
    ));
    if unreleased_changelog(&root).contains(OLD_PATH) {
        found.push("CHANGELOG.md [Unreleased]".to_owned());
    }
    assert!(found.is_empty(), "old path still referenced in: {found:?}");
}

// ---- the rule index and tier-rule scopes cover every new crate ----

const NEW_CRATE_DIRS: &[&str] = &[
    "process",
    "storage",
    "platform",
    "test-support",
    "monitor",
    "report",
    "load",
    "mock",
    "ai",
    "proto-mqtt",
];

const TIER_RULES: &[&str] = &[
    "rust-pure-crates",
    "rust-infra-crates",
    "rust-protocol-crates",
    "rust-engine",
    "rust-feature-crates",
    "rust-composition-root",
    "rust-crate-manifest",
];

/// The `scope:` frontmatter value of `.omp/rules/<rule>.md`.
pub(super) fn rule_scope(rule: &str) -> String {
    let path = repo_root().join(format!(".omp/rules/{rule}.md"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.lines()
        .skip(1)
        .take_while(|l| l.trim() != "---")
        .find_map(|l| l.strip_prefix("scope:"))
        .unwrap_or_else(|| panic!("{rule} has no scope frontmatter"))
        .trim()
        .to_owned()
}

#[test]
fn ac01_i_architecture_index_lists_every_new_crate_path() {
    let index = std::fs::read_to_string(repo_root().join(".omp/rules/architecture-index.md"))
        .expect("architecture-index.md");
    let missing: Vec<String> = NEW_CRATE_DIRS
        .iter()
        .map(|c| format!("`crates/{c}/**`"))
        .filter(|p| !index.contains(p.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "architecture-index.md lacks {missing:?}"
    );
    assert!(
        !index.contains("crates/store/"),
        "architecture-index.md still names crates/store/"
    );
}

#[test]
fn ac01_i_tier_rule_scopes_cover_every_new_crate() {
    let scopes: Vec<String> = TIER_RULES.iter().map(|r| rule_scope(r)).collect();
    let tests_scope = rule_scope("rust-tests");
    let uncovered: Vec<&str> = NEW_CRATE_DIRS
        .iter()
        .copied()
        .filter(|c| {
            if *c == "test-support" {
                return !tests_scope.contains("(crates/test-support/");
            }
            let own = format!("(crates/{c}/");
            !scopes.iter().any(|s| {
                s.contains(&own) || (c.starts_with("proto-") && s.contains("(crates/proto-*/"))
            })
        })
        .collect();
    assert!(uncovered.is_empty(), "no rule scope covers {uncovered:?}");
}
