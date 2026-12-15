use std::collections::BTreeMap;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::*;
use crate::{Id, Request, RequestKind};

const ITEM: &str = "01HZX3V7K2Q4M8N6P0R5S9T1WY";

fn item() -> Id {
    serde_json::from_value(json!(ITEM)).unwrap()
}

fn assert_wire<T>(value: &T, wire: Value)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    assert_eq!(serde_json::to_value(value).unwrap(), wire);
    assert_eq!(&serde_json::from_value::<T>(wire).unwrap(), value);
}

fn round_trip<T>(value: &T) -> Value
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let wire = serde_json::to_value(value).unwrap();
    let text = serde_json::to_string(value).unwrap();
    assert_eq!(&serde_json::from_str::<T>(&text).unwrap(), value);
    wire
}

#[test]
fn ac01_a_enums_use_snake_case_strings() {
    for (state, wire) in [
        (GitFileState::New, "new"),
        (GitFileState::Modified, "modified"),
        (GitFileState::Deleted, "deleted"),
        (GitFileState::Renamed, "renamed"),
        (GitFileState::Conflicted, "conflicted"),
    ] {
        assert_wire(&state, json!(wire));
    }
    for (mark, wire) in [
        (GitMark::New, "new"),
        (GitMark::Modified, "modified"),
        (GitMark::Conflicted, "conflicted"),
    ] {
        assert_wire(&mark, json!(wire));
    }
    assert_wire(&GitSide::Ours, json!("ours"));
    assert_wire(&GitSide::Theirs, json!("theirs"));
    for (kind, wire) in [
        (GitSyncKind::Fetch, "fetch"),
        (GitSyncKind::Pull, "pull"),
        (GitSyncKind::Push, "push"),
    ] {
        assert_wire(&kind, json!(wire));
    }
    assert!(serde_json::from_value::<GitMark>(json!("deleted")).is_err());
    assert!(serde_json::from_value::<GitFileState>(json!("New")).is_err());
}

#[test]
fn ac01_b_resolution_is_tagged_by_type() {
    assert_wire(&GitResolution::Ours, json!({"type": "ours"}));
    assert_wire(&GitResolution::Theirs, json!({"type": "theirs"}));
    let keep = BTreeMap::from([("url".to_owned(), GitSide::Theirs)]);
    assert_wire(
        &GitResolution::Fields { keep },
        json!({"type": "fields", "keep": {"url": "theirs"}}),
    );
    assert!(serde_json::from_value::<GitResolution>(json!({"type": "fields"})).is_err());
    assert!(serde_json::from_value::<GitResolution>(json!("ours")).is_err());
}

#[test]
fn ac01_c_structs_round_trip_and_write_null_for_none() {
    let file = GitFile {
        path: "orders/create.req.yaml".into(),
        from: None,
        state: GitFileState::Modified,
        staged: true,
        unstaged: false,
        item: None,
    };
    assert_eq!(
        round_trip(&file),
        json!({
            "path": "orders/create.req.yaml",
            "from": null,
            "state": "modified",
            "staged": true,
            "unstaged": false,
            "item": null,
        })
    );
    let renamed = GitFile {
        path: "b.req.yaml".into(),
        from: Some("a.req.yaml".into()),
        state: GitFileState::Renamed,
        staged: true,
        unstaged: true,
        item: Some(item()),
    };
    let wire = round_trip(&renamed);
    assert_eq!(wire["from"], json!("a.req.yaml"));
    assert_eq!(wire["item"], json!(ITEM));

    let mark = GitItemMark {
        id: item(),
        mark: GitMark::Conflicted,
    };
    assert_eq!(round_trip(&mark), json!({"id": ITEM, "mark": "conflicted"}));

    let merge = GitMerge {
        theirs: "origin/main".into(),
        remote: None,
        commits: 2,
    };
    assert_eq!(
        round_trip(&merge),
        json!({"theirs": "origin/main", "remote": null, "commits": 2})
    );

    let detached = GitRepo {
        branch: None,
        head: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        merging: None,
    };
    assert_eq!(
        round_trip(&detached),
        json!({
            "branch": null,
            "head": null,
            "upstream": null,
            "ahead": 0,
            "behind": 0,
            "merging": null,
        })
    );
    let repo = GitRepo {
        branch: Some("main".into()),
        head: Some("abc1234".into()),
        upstream: Some("origin/main".into()),
        ahead: 1,
        behind: 3,
        merging: Some(GitMerge {
            theirs: "origin/main".into(),
            remote: Some("origin".into()),
            commits: 3,
        }),
    };
    round_trip(&repo);

    let none = GitStatus {
        available: false,
        repo: None,
        files: vec![],
        items: vec![],
    };
    assert_eq!(
        round_trip(&none),
        json!({"available": false, "repo": null, "files": [], "items": []})
    );
    let status = GitStatus {
        available: true,
        repo: Some(repo),
        files: vec![file, renamed],
        items: vec![mark],
    };
    round_trip(&status);

    let branch = GitBranch {
        name: "feature".into(),
        current: false,
        upstream: None,
        ahead: 0,
        behind: 0,
    };
    assert_eq!(
        round_trip(&branch),
        json!({
            "name": "feature",
            "current": false,
            "upstream": null,
            "ahead": 0,
            "behind": 0,
        })
    );

    let commit = GitCommit {
        id: "abc1234def5678abc1234def5678abc1234def56".into(),
        short: "abc1234".into(),
        summary: "Add orders".into(),
        author: "Ada".into(),
        mine: true,
        time_ms: 1_700_000_000_000,
    };
    assert_eq!(
        round_trip(&commit),
        json!({
            "id": "abc1234def5678abc1234def5678abc1234def56",
            "short": "abc1234",
            "summary": "Add orders",
            "author": "Ada",
            "mine": true,
            "time_ms": 1_700_000_000_000_i64,
        })
    );

    let diff = GitDiff {
        path: "README".into(),
        staged: false,
        binary: false,
        text: "@@ -1 +1 @@\n-a\n+b\n".into(),
    };
    assert_eq!(
        round_trip(&diff),
        json!({
            "path": "README",
            "staged": false,
            "binary": false,
            "text": "@@ -1 +1 @@\n-a\n+b\n",
        })
    );

    let field = GitConflictField {
        key: "url".into(),
        ours: Some("https://a".into()),
        theirs: None,
    };
    assert_eq!(
        round_trip(&field),
        json!({"key": "url", "ours": "https://a", "theirs": null})
    );

    let bare = GitConflict {
        path: "notes.txt".into(),
        item: None,
        base: None,
        ours: None,
        theirs: None,
        fields: vec![],
        ours_text: None,
        theirs_text: None,
    };
    assert_eq!(
        round_trip(&bare),
        json!({
            "path": "notes.txt",
            "item": null,
            "base": null,
            "ours": null,
            "theirs": null,
            "fields": [],
            "ours_text": null,
            "theirs_text": null,
        })
    );
    let request = Request::new_of_kind("Create order", RequestKind::Http);
    let conflict = GitConflict {
        path: "orders/create.req.yaml".into(),
        item: Some(item()),
        base: Some(request.clone()),
        ours: Some(request.clone()),
        theirs: Some(request),
        fields: vec![field],
        ours_text: Some("ours".into()),
        theirs_text: Some("theirs".into()),
    };
    round_trip(&conflict);
}

#[test]
fn ac01_d_log_limit_is_twenty() {
    assert_eq!(GIT_LOG_LIMIT, 20);
}
