//! What New Workspace asks of Git, through the `git` command line: whether it is
//! installed, and a repository with a first commit of the workspace files.

use std::path::Path;
use std::process::{Command, Output};

use sendrook_model::Diagnostic;

/// The Git program run for [`available`] and [`init_repo`].
pub(crate) const GIT: &str = "git";

/// `.gitignore` entries a new workspace gets when asked for one, on top of the
/// `.sendrook/` and `.env` lines every save keeps there.
pub(crate) const GITIGNORE_GENERAL: [&str; 4] = [".env.local", ".DS_Store", "Thumbs.db", "*.log"];

/// Whether `program --version` runs and succeeds.
pub(crate) fn available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// `git init` in `dir`, then a first commit of every file there named after the
/// workspace. A step that fails becomes the `workspace.git_failed` warning; the
/// workspace stays as created.
pub(crate) fn init_repo(program: &str, dir: &Path, name: &str) -> Option<Diagnostic> {
    let message = format!("Create workspace {name}");
    let steps: [&[&str]; 3] = [
        &["init", "--quiet"],
        &["add", "--all"],
        &["commit", "--quiet", "--message", &message],
    ];
    for args in steps {
        let reason = match Command::new(program).args(args).current_dir(dir).output() {
            Ok(Output { status, .. }) if status.success() => continue,
            Ok(Output { stderr, .. }) => String::from_utf8_lossy(&stderr).trim().to_owned(),
            Err(e) => e.to_string(),
        };
        return Some(
            Diagnostic::new("workspace.git_failed", format!("git {}: {reason}", args[0]))
                .arg("step", args[0])
                .arg("reason", reason),
        );
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const MISSING: &str = "sendrook-test-no-such-git";

    #[test]
    fn a_missing_program_is_not_available_and_init_reports_it() {
        assert!(!available(MISSING));
        let dir = tempfile::tempdir().unwrap();
        let warning = init_repo(MISSING, dir.path(), "W").expect("a warning");
        assert_eq!(warning.code, "workspace.git_failed");
        assert_eq!(warning.args.get("step").map(String::as_str), Some("init"));
        assert!(!dir.path().join(".git").exists());
    }
}
