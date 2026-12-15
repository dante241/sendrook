//! The source control DTOs of `sendrook_model` on the wire: enum strings, the tagged
//! resolution, round trips with every `None` written as `null`, the log limit.

use std::collections::BTreeMap;

use sendrook_model::{
    GIT_LOG_LIMIT, GitBranch, GitCommit, GitConflict, GitConflictField, GitDiff, GitFile,
    GitFileState, GitItemMark, GitMark, GitMerge, GitRepo, GitResolution, GitSide, GitStatus,
    GitSyncKind, Id, Request,
};
use serde_json::{Value, json};

/// `x`, typed like `_like` (drives the deserialization target).
fn typed<T>(_like: &T, x: T) -> T {
    x
}

/// Serializes `v` and reads it back equal (same type); the JSON.
macro_rules! round {
    ($v:expr) => {{
        let v = &$v;
        let got = serde_json::to_value(v).unwrap();
        let back = typed(v, serde_json::from_value(got.clone()).unwrap());
        let again = serde_json::to_value(&back).unwrap();
        assert_eq!(&back, v, "{got}");
        assert_eq!(again, got);
        got
    }};
}

/// [`round!`] and the JSON equals `expected`.
macro_rules! wire {
    ($v:expr, $expected:expr $(,)?) => {{
        let got = round!($v);
        assert_eq!(got, $expected);
    }};
}

fn request(url: &str) -> Request {
    serde_json::from_value(json!({
        "id": Id::new(), "name": "Create order", "method": "POST", "url": url,
    }))
    .unwrap()
}

#[test]
fn ac01_a_enums_are_snake_case_strings() {
    for (v, s) in [
        (GitFileState::New, "new"),
        (GitFileState::Modified, "modified"),
        (GitFileState::Deleted, "deleted"),
        (GitFileState::Renamed, "renamed"),
        (GitFileState::Conflicted, "conflicted"),
    ] {
        wire!(v, json!(s));
    }
    for (v, s) in [
        (GitMark::New, "new"),
        (GitMark::Modified, "modified"),
        (GitMark::Conflicted, "conflicted"),
    ] {
        wire!(v, json!(s));
    }
    wire!(GitSide::Ours, json!("ours"));
    wire!(GitSide::Theirs, json!("theirs"));
    wire!(GitSyncKind::Fetch, json!("fetch"));
    wire!(GitSyncKind::Pull, json!("pull"));
    wire!(GitSyncKind::Push, json!("push"));
}

#[test]
fn ac01_b_resolution_is_tagged_by_type() {
    wire!(GitResolution::Ours, json!({"type": "ours"}));
    wire!(GitResolution::Theirs, json!({"type": "theirs"}));
    let keep = BTreeMap::from([("url".to_owned(), GitSide::Theirs)]);
    wire!(
        GitResolution::Fields { keep },
        json!({"type": "fields", "keep": {"url": "theirs"}}),
    );
    assert!(serde_json::from_value::<GitResolution>(json!({"type": "fields"})).is_err());
}

#[test]
fn ac01_c_dtos_round_trip_and_write_none_as_null() {
    let id = Id::new();
    let renamed = GitFile {
        path: "y.req.yaml".into(),
        from: Some("x.req.yaml".into()),
        state: GitFileState::Renamed,
        staged: true,
        unstaged: false,
        item: Some(id),
    };
    round!(renamed);
    let plain = GitFile {
        path: "sendrook.yaml".into(),
        from: None,
        state: GitFileState::Modified,
        staged: false,
        unstaged: true,
        item: None,
    };
    let v = round!(plain);
    assert_eq!(v["from"], Value::Null, "{v}");
    assert_eq!(v["item"], Value::Null, "{v}");

    let merge = GitMerge {
        theirs: "origin/main".into(),
        remote: Some("origin".into()),
        commits: 1,
    };
    round!(merge);
    let v = round!(GitMerge {
        theirs: "abc1234".into(),
        remote: None,
        commits: 2,
    });
    assert_eq!(v["remote"], Value::Null, "{v}");

    let repo = GitRepo {
        branch: Some("main".into()),
        head: Some("abc1234".into()),
        upstream: Some("origin/main".into()),
        ahead: 1,
        behind: 2,
        merging: Some(merge),
    };
    round!(repo);
    let bare = GitRepo {
        branch: None,
        head: None,
        upstream: None,
        ahead: 0,
        behind: 0,
        merging: None,
    };
    let v = round!(bare);
    for key in ["branch", "head", "upstream", "merging"] {
        assert_eq!(v[key], Value::Null, "{key}: {v}");
    }

    let mark = GitItemMark {
        id,
        mark: GitMark::Conflicted,
    };
    round!(mark);
    round!(GitStatus {
        available: true,
        repo: Some(repo),
        files: vec![renamed, plain],
        items: vec![mark],
    });
    let v = round!(GitStatus {
        available: false,
        repo: None,
        files: vec![],
        items: vec![],
    });
    assert_eq!(v["repo"], Value::Null, "{v}");
    assert_eq!(v["files"], json!([]), "{v}");
    assert_eq!(v["items"], json!([]), "{v}");

    round!(GitBranch {
        name: "main".into(),
        current: true,
        upstream: Some("origin/main".into()),
        ahead: 1,
        behind: 0,
    });
    let v = round!(GitBranch {
        name: "lone".into(),
        current: false,
        upstream: None,
        ahead: 0,
        behind: 0,
    });
    assert_eq!(v["upstream"], Value::Null, "{v}");

    round!(GitCommit {
        id: "0123456789abcdef0123456789abcdef01234567".into(),
        short: "0123456".into(),
        summary: "feat: v2".into(),
        author: "Ada".into(),
        mine: true,
        time_ms: 1_700_000_000_000,
    });
    round!(GitDiff {
        path: "a.req.yaml".into(),
        staged: false,
        binary: false,
        text: "@@ -1 +1 @@\n-a\n+b\n".into(),
    });

    let field = GitConflictField {
        key: "settings.timeout".into(),
        ours: None,
        theirs: Some("5000".into()),
    };
    let v = round!(field);
    assert_eq!(v["ours"], Value::Null, "{v}");

    round!(GitConflict {
        path: "collections/shop/create-order.req.yaml".into(),
        item: Some(id),
        base: Some(request("{{baseUrl}}/orders")),
        ours: Some(request("{{baseUrl}}/v2/orders")),
        theirs: Some(request("{{baseUrl}}/orders/new")),
        fields: vec![field],
        ours_text: Some("ours\n".into()),
        theirs_text: Some("theirs\n".into()),
    });
    let v = round!(GitConflict {
        path: "sendrook.yaml".into(),
        item: None,
        base: None,
        ours: None,
        theirs: None,
        fields: vec![],
        ours_text: None,
        theirs_text: None,
    });
    for key in ["item", "base", "ours", "theirs", "ours_text", "theirs_text"] {
        assert_eq!(v[key], Value::Null, "{key}: {v}");
    }
    assert_eq!(v["fields"], json!([]), "{v}");
}

#[test]
fn ac01_d_log_limit_is_20() {
    assert_eq!(GIT_LOG_LIMIT, 20);
}
