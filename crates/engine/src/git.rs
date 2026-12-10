//! What New Workspace asks of Git, through the `git` command line: whether it is
//! installed, and a repository with a first commit of the workspace files.

use std::ffi::OsStr;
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

/// `git init` in `dir`, then a first commit named after the workspace of `files`
/// (relative to `dir`): the files the workspace was created with. Only a folder
/// the workspace was created in from scratch (`fresh`: missing or empty before)
/// that is not inside a Git work tree already gets a repository; otherwise the
/// `workspace.git_not_empty` or `workspace.git_inside_repo` warning says why
/// none was made. A step that fails becomes the `workspace.git_failed` warning.
/// The workspace stays as created either way.
pub(crate) fn init_repo(
    program: &str,
    dir: &Path,
    name: &str,
    fresh: bool,
    files: &[&Path],
) -> Option<Diagnostic> {
    let path = dir.display().to_string();
    if !fresh {
        return Some(
            Diagnostic::new(
                "workspace.git_not_empty",
                format!("{path} already held files; no Git repository was made"),
            )
            .arg("path", path),
        );
    }
    let inside = Command::new(program)
        .args(["rev-parse", "--is-inside-work-tree"])
        .current_dir(dir)
        .output()
        .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"true");
    if inside {
        return Some(
            Diagnostic::new(
                "workspace.git_inside_repo",
                format!("{path} is inside a Git repository; no new one was made"),
            )
            .arg("path", path),
        );
    }
    let message = format!("Create workspace {name}");
    let mut add: Vec<&OsStr> = vec!["add".as_ref(), "--".as_ref()];
    add.extend(files.iter().map(|f| f.as_os_str()));
    let steps: [Vec<&OsStr>; 3] = [
        vec!["init".as_ref(), "--quiet".as_ref()],
        add,
        vec![
            "commit".as_ref(),
            "--quiet".as_ref(),
            "--message".as_ref(),
            message.as_ref(),
        ],
    ];
    for args in steps {
        let reason = match Command::new(program).args(&args).current_dir(dir).output() {
            Ok(Output { status, .. }) if status.success() => continue,
            Ok(Output { stderr, .. }) => String::from_utf8_lossy(&stderr).trim().to_owned(),
            Err(e) => e.to_string(),
        };
        let step = args[0].to_string_lossy().into_owned();
        return Some(
            Diagnostic::new("workspace.git_failed", format!("git {step}: {reason}"))
                .arg("step", step)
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
        let warning = init_repo(MISSING, dir.path(), "W", true, &[]).expect("a warning");
        assert_eq!(warning.code, "workspace.git_failed");
        assert_eq!(warning.args.get("step").map(String::as_str), Some("init"));
        assert!(!dir.path().join(".git").exists());
    }

    /// `git <args>` in `dir`: its stdout when it succeeds.
    fn git(dir: &Path, args: &[&str]) -> Option<String> {
        let out = Command::new(GIT)
            .args(args)
            .current_dir(dir)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn needs_git() {
        assert!(available(GIT), "this test needs the git command line");
    }

    #[test]
    fn a_folder_that_held_files_gets_no_repository() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "mine").unwrap();
        let warning = init_repo(GIT, dir.path(), "W", false, &[]).expect("a warning");
        assert_eq!(warning.code, "workspace.git_not_empty");
        assert!(!dir.path().join(".git").exists());
    }

    #[test]
    fn a_folder_inside_a_work_tree_gets_no_nested_repository() {
        needs_git();
        let outer = tempfile::tempdir().unwrap();
        git(outer.path(), &["init", "--quiet"]).expect("git init");
        let dir = outer.path().join("api");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("sendrook.yaml"), "name: W\n").unwrap();
        let warning =
            init_repo(GIT, &dir, "W", true, &[Path::new("sendrook.yaml")]).expect("a warning");
        assert_eq!(warning.code, "workspace.git_inside_repo");
        assert!(!dir.join(".git").exists());
        assert_eq!(git(outer.path(), &["ls-files"]).as_deref(), Some(""));
    }

    #[test]
    fn only_the_files_given_are_added() {
        needs_git();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sendrook.yaml"), "name: W\n").unwrap();
        std::fs::write(dir.path().join("stray.txt"), "not ours").unwrap();
        // The commit needs a Git identity; what was added is the point here.
        let _ = init_repo(GIT, dir.path(), "W", true, &[Path::new("sendrook.yaml")]);
        assert_eq!(
            git(dir.path(), &["ls-files"]).as_deref(),
            Some("sendrook.yaml")
        );
    }
}
