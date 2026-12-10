//! AC-08.h (engine part) and AC-30.l (codes): the new warning `workspace.trash_unavailable`
//! is in `WARNING_CODES`, the new errors (`workspace.in_use`, `workspace.move_target_exists`,
//! `workspace.invalid_name`, `workspace.trash_unavailable` as the error of a workspace
//! trash, and `workspace.not_recent`) are in `ERROR_CODES`, and every one has an en + vi key (`.` → `-`) in
//! `locales/<lang>/errors.ftl`.

use std::path::{Path, PathBuf};

use sendrook_engine::{ERROR_CODES, WARNING_CODES};

const NEW_WARNINGS: [&str; 1] = ["workspace.trash_unavailable"];

const NEW_ERRORS: [&str; 5] = [
    "workspace.in_use",
    "workspace.move_target_exists",
    "workspace.invalid_name",
    "workspace.trash_unavailable",
    "workspace.not_recent",
];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

/// Message ids defined in an `.ftl` text (`id = …` at the start of a line).
fn ftl_ids(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with([' ', '\t', '#', '.']))
        .filter_map(|l| l.split_once('=').map(|(id, _)| id.trim()))
        .collect()
}

#[test]
fn ac08_h_trash_unavailable_is_a_registered_warning() {
    for code in NEW_WARNINGS {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
}

#[test]
fn ac30_l_new_workspace_errors_are_registered() {
    for code in NEW_ERRORS {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
}

#[test]
fn ac08_h_ac30_l_new_codes_have_en_and_vi_messages() {
    for lang in ["en", "vi"] {
        let path = repo_root().join("locales").join(lang).join("errors.ftl");
        let text = std::fs::read_to_string(&path).unwrap();
        let ids = ftl_ids(&text);
        let missing: Vec<&str> = NEW_WARNINGS
            .iter()
            .chain(NEW_ERRORS.iter())
            .copied()
            .filter(|c| !ids.contains(&c.replace('.', "-").as_str()))
            .collect();
        assert!(missing.is_empty(), "{lang}/errors.ftl lacks {missing:?}");
    }
}
