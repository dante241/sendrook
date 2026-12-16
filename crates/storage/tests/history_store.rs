//! History store: schema and versioning, insert/get/body, search and paging per
//! workspace, retention over every workspace, and the change revision.

use std::collections::BTreeSet;
use std::path::Path;

use sendrook_model::{
    Diagnostic, HeaderOrigin, HistoryBody, HistoryCursor, HistoryEntry, HistoryOutcome,
    HistoryQuery, HistoryResponse, HistorySettings, HttpVersion, Id, Request, SentHeader,
    SentRequest, Size,
};
use sendrook_storage::{History, NewEntry, SCHEMA_VERSION, StoredBody};

#[path = "history_store/runs.rs"]
mod runs;

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
const NOW: i64 = 100 * DAY;

/// Deterministic id: a ULID made of decimal digits.
fn id(n: u64) -> Id {
    format!("{n:026}").parse().unwrap()
}

fn cv_api() -> Id {
    id(9_000_001)
}

fn billing() -> Id {
    id(9_000_002)
}

fn request(name: &str, method: &str, url: &str) -> Request {
    serde_json::from_value(serde_json::json!({
        "id": id(5_000_000).to_string(),
        "name": name,
        "method": method,
        "url": url,
    }))
    .unwrap()
}

/// A completed GET with no body; tests adjust the fields they care about.
fn entry(n: u64, workspace_id: Id, name: &str, path: &str, started_unix_ms: i64) -> NewEntry {
    let url = format!("http://127.0.0.1:8080{path}");
    NewEntry {
        id: id(n),
        workspace_id,
        request_id: id(1_000_000 + n),
        request_name: name.to_owned(),
        environment_id: None,
        environment_name: None,
        started_unix_ms,
        elapsed_us: Some(1200),
        method: "GET".to_owned(),
        url: url.clone(),
        outcome: HistoryOutcome::Completed,
        status: Some(200),
        reason: Some("OK".to_owned()),
        error_code: None,
        body_len: 0,
        truncated: false,
        redacted: false,
        parent_id: None,
        request: request(name, "GET", &format!("{{{{baseUrl}}}}{path}")),
        sent: None,
        request_body: HistoryBody::None,
        response: Some(HistoryResponse {
            status: 200,
            reason: "OK".to_owned(),
            version: HttpVersion::Http11,
            headers: Vec::new(),
            size: Size::default(),
            timing: None,
            mime: Some("application/json".to_owned()),
        }),
        body: None,
        warnings: Vec::new(),
        tests: vec![],
        script_logs: vec![],
        search_headers: String::new(),
    }
}

fn with_body(mut e: NewEntry, body: &[u8]) -> NewEntry {
    e.body_len = body.len() as u64;
    e.body = Some(body.to_vec());
    e
}

fn limits() -> HistorySettings {
    HistorySettings::default()
}

fn query(text: Option<&str>, limit: u32) -> HistoryQuery {
    HistoryQuery {
        text: text.map(str::to_owned),
        request_id: None,
        before: None,
        limit,
    }
}

fn names(h: &History, workspace_id: Id, text: &str) -> Vec<String> {
    h.list(workspace_id, &query(Some(text), 0))
        .unwrap()
        .entries
        .into_iter()
        .map(|s| s.request_name)
        .collect()
}

/// Workspace `cv-api` with `Login`, `Me`, `Refresh token`, `Health` (oldest first)
/// and workspace `billing` with `Invoice token`. Values are already masked.
fn seeded(h: &History) {
    let mut login = with_body(
        entry(1, cv_api(), "Login", "/auth/login", NOW - 4000),
        br#"{"access_token": "***", "token_type": "Bearer", "expires_in": 900}"#,
    );
    login.method = "POST".to_owned();
    login.request_body = HistoryBody::Text {
        text: r#"{"user":"ann","password":"***"}"#.to_owned(),
        truncated: false,
    };
    login.search_headers = "content-type: application/json".to_owned();
    login.redacted = true;

    let mut me = with_body(entry(2, cv_api(), "Me", "/me", NOW - 3000), br#"{"id":42}"#);
    me.search_headers = "authorization: ***\naccept: */*".to_owned();
    me.redacted = true;

    let mut refresh = with_body(
        entry(
            3,
            cv_api(),
            "Refresh token",
            "/auth/refresh_token?token=***",
            NOW - 2000,
        ),
        br#"{"error":"expired","message":"refresh failed"}"#,
    );
    refresh.method = "POST".to_owned();
    refresh.status = Some(401);
    refresh.reason = Some("Unauthorized".to_owned());

    let mut health = with_body(
        entry(4, cv_api(), "Health", "/health", NOW - 1000),
        br#"{"ok":true}"#,
    );
    health.search_headers = "content-type: application/json\nx-request-id: 1".to_owned();

    let invoice = with_body(
        entry(
            5,
            billing(),
            "Invoice token",
            "/invoices?token=***",
            NOW - 500,
        ),
        br#"{"token":"***"}"#,
    );

    for e in [login, me, refresh, health, invoice] {
        h.insert(e, &limits(), NOW).unwrap();
    }
}

fn user_version(path: &Path) -> i64 {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap()
}

// ---- AC-01.d / AC-01.e / AC-01.f: schema, reopen, newer schema ----

#[test]
fn open_creates_schema_v1_and_keeps_entries_across_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let inserted = {
        let h = History::open(&path).unwrap();
        h.insert(entry(1, cv_api(), "Me", "/me", NOW), &limits(), NOW)
            .unwrap()
    };

    assert_eq!(user_version(&path), SCHEMA_VERSION);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let tables: BTreeSet<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(tables.contains("entry"), "tables: {tables:?}");
    assert!(tables.contains("entry_fts"), "tables: {tables:?}");
    drop(conn);

    let h = History::open(&path).unwrap();
    let got = h.get(id(1)).unwrap().expect("entry survives reopen");
    assert_eq!(got.summary, inserted);
    assert_eq!(h.count().unwrap(), 1);
}

#[test]
fn open_refuses_newer_schema_without_touching_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    drop(History::open(&path).unwrap());
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA user_version = 99").unwrap();
    }
    let before = std::fs::read(&path).unwrap();

    let err = History::open(&path).err().expect("newer schema is refused");
    assert_eq!(err.code(), "history.too_new");

    assert_eq!(std::fs::read(&path).unwrap(), before, "file was modified");
    assert_eq!(user_version(&path), 99);
}

#[test]
fn open_on_unusable_path_fails_with_a_history_code() {
    let dir = tempfile::tempdir().unwrap();
    let err = History::open(dir.path())
        .err()
        .expect("a directory is not a database");
    assert!(
        matches!(err.code(), "history.unavailable" | "history.io"),
        "code: {}",
        err.code()
    );
}

#[test]
fn memory_store_has_the_same_schema() {
    let h = History::memory().unwrap();
    seeded(&h);
    assert_eq!(h.count().unwrap(), 5);
    assert_eq!(names(&h, cv_api(), "token"), ["Refresh token", "Login"]);
}

// ---- insert / get / body ----

#[test]
fn insert_returns_summary_with_url_path_preview() {
    let h = History::memory().unwrap();
    let mut e = with_body(
        entry(1, cv_api(), "Login", "/auth/login?next=%2F", NOW),
        b"{}",
    );
    e.method = "POST".to_owned();
    e.environment_id = Some(id(77));
    e.environment_name = Some("Development".to_owned());
    e.redacted = true;
    let summary = h.insert(e, &limits(), NOW).unwrap();

    assert_eq!(summary.id, id(1));
    assert_eq!(summary.workspace_id, cv_api());
    assert_eq!(summary.request_id, id(1_000_001));
    assert_eq!(summary.request_name, "Login");
    assert_eq!(summary.environment_id, Some(id(77)));
    assert_eq!(summary.environment_name.as_deref(), Some("Development"));
    assert_eq!(summary.started_unix_ms, NOW);
    assert_eq!(summary.elapsed_us, Some(1200));
    assert_eq!(summary.method, "POST");
    assert_eq!(summary.url, "http://127.0.0.1:8080/auth/login?next=%2F");
    assert_eq!(summary.outcome, HistoryOutcome::Completed);
    assert_eq!(summary.status, Some(200));
    assert_eq!(summary.reason.as_deref(), Some("OK"));
    assert_eq!(summary.body_len, 2);
    assert!(summary.redacted);
    assert_eq!(summary.preview, "/auth/login");

    let page = h.list(cv_api(), &query(None, 0)).unwrap();
    assert_eq!(page.entries, [summary]);
}

#[test]
fn get_and_body_return_what_was_inserted() {
    let h = History::memory().unwrap();
    let mut e = with_body(
        entry(1, cv_api(), "Login", "/auth/login", NOW),
        b"0123456789",
    );
    e.body_len = 50;
    e.truncated = true;
    e.parent_id = Some(id(42));
    e.method = "POST".to_owned();
    e.request = request("Login", "POST", "{{baseUrl}}/auth/login");
    e.sent = Some(SentRequest {
        method: "POST".to_owned(),
        url: "http://127.0.0.1:8080/auth/login".to_owned(),
        version: HttpVersion::Http11,
        headers: vec![SentHeader {
            name: "Authorization".to_owned(),
            value: "***".to_owned(),
            origin: HeaderOrigin::auto(),
        }],
        body_size: 31,
    });
    e.request_body = HistoryBody::Form {
        fields: vec![("user".to_owned(), "ann".to_owned())],
    };
    e.response = Some(HistoryResponse {
        status: 201,
        reason: "Created".to_owned(),
        version: HttpVersion::Http2,
        headers: vec![("X-Request-Id".to_owned(), "1".to_owned())],
        size: Size {
            headers: 40,
            wire: 50,
            body: 50,
        },
        timing: None,
        mime: Some("text/plain".to_owned()),
    });
    e.warnings = vec![Diagnostic::new("history.masked_fields", "masked")];
    let expected_sent = e.sent.clone();
    let expected_request = e.request.clone();
    let expected_body = e.request_body.clone();
    let expected_response = e.response.clone();
    let expected_warnings = e.warnings.clone();
    let summary = h.insert(e, &limits(), NOW).unwrap();

    let got: HistoryEntry = h.get(id(1)).unwrap().expect("stored");
    assert_eq!(got.summary, summary);
    assert!(got.summary.truncated);
    assert_eq!(got.summary.body_len, 50);
    assert_eq!(got.parent_id, Some(id(42)));
    assert_eq!(got.request, expected_request);
    assert_eq!(got.sent, expected_sent);
    assert_eq!(got.request_body, expected_body);
    assert_eq!(got.response, expected_response);
    assert_eq!(got.warnings, expected_warnings);

    let StoredBody {
        bytes,
        truncated,
        mime,
    } = h.body(id(1)).unwrap().expect("body stored");
    assert_eq!(bytes, b"0123456789");
    assert!(truncated);
    assert_eq!(mime.as_deref(), Some("text/plain"));

    assert_eq!(h.get(id(2)).unwrap(), None);
    assert_eq!(h.body(id(2)).unwrap(), None);
}

#[test]
fn failed_send_is_stored_without_response() {
    let h = History::memory().unwrap();
    let mut e = entry(1, cv_api(), "Me", "/me", NOW);
    e.outcome = HistoryOutcome::Failed;
    e.status = None;
    e.reason = None;
    e.elapsed_us = None;
    e.error_code = Some("http.connect".to_owned());
    e.response = None;
    h.insert(e, &limits(), NOW).unwrap();

    let got = h.get(id(1)).unwrap().expect("stored");
    assert_eq!(got.summary.outcome, HistoryOutcome::Failed);
    assert_eq!(got.summary.error_code.as_deref(), Some("http.connect"));
    assert_eq!(got.summary.status, None);
    assert_eq!(got.response, None);
}

// ---- AC-07.a–f: search within one workspace ----

#[test]
fn search_three_chars_matches_name_url_headers_and_bodies_of_one_workspace() {
    let h = History::memory().unwrap();
    seeded(&h);
    // Login: response body; Refresh token: name + URL. Me, Health and billing do not match.
    assert_eq!(names(&h, cv_api(), "token"), ["Refresh token", "Login"]);
    assert_eq!(names(&h, billing(), "token"), ["Invoice token"]);
}

#[test]
fn search_is_case_insensitive() {
    let h = History::memory().unwrap();
    seeded(&h);
    assert_eq!(names(&h, cv_api(), "TOKEN"), ["Refresh token", "Login"]);
    assert_eq!(names(&h, cv_api(), "Access_Token"), ["Login"]);
}

#[test]
fn search_matches_header_lines_and_request_body() {
    let h = History::memory().unwrap();
    seeded(&h);
    assert_eq!(names(&h, cv_api(), "x-request-id"), ["Health"]);
    assert_eq!(names(&h, cv_api(), "X-Request-Id: 1"), ["Health"]);
    assert_eq!(names(&h, cv_api(), "\"user\":\"ann\""), ["Login"]);
}

#[test]
fn search_short_text_matches_only_url_and_name() {
    let h = History::memory().unwrap();
    seeded(&h);
    // "me" also occurs in the body of `Refresh token` ("message"): bodies are not searched.
    assert_eq!(names(&h, cv_api(), "me"), ["Me"]);
    assert_eq!(names(&h, cv_api(), "ME"), ["Me"]);
}

#[test]
fn empty_text_lists_every_entry_of_the_workspace_newest_first() {
    let h = History::memory().unwrap();
    seeded(&h);
    let all = |text: Option<&str>| -> Vec<String> {
        h.list(cv_api(), &query(text, 0))
            .unwrap()
            .entries
            .into_iter()
            .map(|s| s.request_name)
            .collect()
    };
    let expected = ["Health", "Refresh token", "Me", "Login"];
    assert_eq!(all(None), expected);
    assert_eq!(all(Some("")), expected);
}

#[test]
fn search_does_not_find_masked_secret() {
    let h = History::memory().unwrap();
    seeded(&h);
    assert!(names(&h, cv_api(), "s3cr3t-abc123").is_empty());
}

#[test]
fn search_treats_fts_syntax_as_literal_text() {
    let h = History::memory().unwrap();
    seeded(&h);
    assert!(names(&h, cv_api(), "\"a\" OR b*").is_empty());
    assert_eq!(names(&h, cv_api(), "\"id\":42"), ["Me"]);
    assert_eq!(names(&h, cv_api(), "*/*"), ["Me"]);
}

#[test]
fn search_indexes_only_the_first_64_kib_of_a_body() {
    let h = History::memory().unwrap();
    let mut late = vec![b'a'; 70 * 1024];
    late[66 * 1024..66 * 1024 + 10].copy_from_slice(b"needle-xyz");
    let mut early = vec![b'a'; 70 * 1024];
    early[60 * 1024..60 * 1024 + 10].copy_from_slice(b"needle-xyz");
    h.insert(
        with_body(entry(1, cv_api(), "Late", "/late", NOW - 1), &late),
        &limits(),
        NOW,
    )
    .unwrap();
    assert!(names(&h, cv_api(), "needle-xyz").is_empty());

    h.insert(
        with_body(entry(2, cv_api(), "Early", "/early", NOW), &early),
        &limits(),
        NOW,
    )
    .unwrap();
    assert_eq!(names(&h, cv_api(), "needle-xyz"), ["Early"]);
}

#[test]
fn list_filters_by_request_id() {
    let h = History::memory().unwrap();
    seeded(&h);
    let mut again = entry(6, cv_api(), "Me", "/me", NOW - 100);
    again.request_id = id(1_000_002);
    h.insert(again, &limits(), NOW).unwrap();

    let q = HistoryQuery {
        request_id: Some(id(1_000_002)),
        ..query(None, 0)
    };
    let ids: Vec<Id> = h
        .list(cv_api(), &q)
        .unwrap()
        .entries
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, [id(6), id(2)]);
}

// ---- AC-07.g / AC-07.k: paging ----

#[test]
fn pages_follow_the_cursor_without_overlap() {
    let h = History::memory().unwrap();
    // Three entries share each timestamp, so the id breaks ties.
    for i in 0..120u64 {
        h.insert(
            entry(100 + i, cv_api(), "Me", "/me", NOW - 1000 + (i / 3) as i64),
            &limits(),
            NOW,
        )
        .unwrap();
    }
    h.insert(entry(999, billing(), "Other", "/x", NOW), &limits(), NOW)
        .unwrap();

    let mut seen = Vec::new();
    let mut before: Option<HistoryCursor> = None;
    let mut sizes = Vec::new();
    loop {
        let q = HistoryQuery {
            before,
            ..query(None, 50)
        };
        let page = h.list(cv_api(), &q).unwrap();
        sizes.push(page.entries.len());
        let last = page.entries.last().map(|s| HistoryCursor {
            started_unix_ms: s.started_unix_ms,
            id: s.id,
        });
        seen.extend(page.entries.iter().map(|s| (s.started_unix_ms, s.id)));
        match page.next {
            Some(next) => {
                assert_eq!(Some(next), last, "next is the cursor of the last entry");
                before = Some(next);
            }
            None => break,
        }
        assert!(sizes.len() < 5, "paging does not end: {sizes:?}");
    }

    assert_eq!(sizes, [50, 50, 20]);
    assert_eq!(seen.len(), 120);
    let unique: BTreeSet<_> = seen.iter().collect();
    assert_eq!(unique.len(), 120, "an entry appears on two pages");
    assert!(
        seen.windows(2).all(|w| w[0] > w[1]),
        "not ordered by (started_unix_ms, id) descending"
    );
}

#[test]
fn search_results_page_too() {
    let h = History::memory().unwrap();
    for i in 0..60u64 {
        h.insert(
            entry(100 + i, cv_api(), "Get token", "/t", NOW - 1000 + i as i64),
            &limits(),
            NOW,
        )
        .unwrap();
    }
    let first = h.list(cv_api(), &query(Some("token"), 50)).unwrap();
    assert_eq!(first.entries.len(), 50);
    let next = first.next.expect("more results");
    let q = HistoryQuery {
        before: Some(next),
        ..query(Some("token"), 50)
    };
    let second = h.list(cv_api(), &q).unwrap();
    assert_eq!(second.entries.len(), 10);
    assert_eq!(second.next, None);
}

#[test]
fn limit_defaults_to_50_and_caps_at_200() {
    let h = History::memory().unwrap();
    for i in 0..210u64 {
        h.insert(
            entry(100 + i, cv_api(), "Me", "/me", NOW - 1000 + i as i64),
            &limits(),
            NOW,
        )
        .unwrap();
    }
    assert_eq!(h.list(cv_api(), &query(None, 0)).unwrap().entries.len(), 50);
    let capped = h.list(cv_api(), &query(None, 300)).unwrap();
    assert_eq!(capped.entries.len(), 200);
    assert!(capped.next.is_some());
    assert_eq!(h.list(cv_api(), &query(None, 7)).unwrap().entries.len(), 7);
}

// ---- AC-06.a–c, AC-06.f: retention over every workspace ----

#[test]
fn retention_keeps_newest_max_entries_over_every_workspace() {
    let h = History::memory().unwrap();
    let start = NOW - DAY;
    for i in 0..3000u64 {
        h.insert(
            entry(10_000 + i, cv_api(), "Me", "/me", start + i as i64),
            &limits(),
            NOW,
        )
        .unwrap();
    }
    for i in 0..2001u64 {
        h.insert(
            entry(
                20_000 + i,
                billing(),
                "Pay",
                "/pay",
                start + 3000 + i as i64,
            ),
            &limits(),
            NOW,
        )
        .unwrap();
    }

    assert_eq!(h.count().unwrap(), 5000);
    assert_eq!(h.get(id(10_000)).unwrap(), None, "oldest entry kept");
    assert!(h.get(id(10_001)).unwrap().is_some());
    assert_eq!(h.stats(cv_api()).unwrap().entries, 2999);
    assert_eq!(h.stats(billing()).unwrap().entries, 2001);
}

#[test]
fn retention_drops_entries_older_than_max_days_on_insert() {
    let h = History::memory().unwrap();
    let old = NOW - 31 * DAY;
    let kept = NOW - (29 * DAY + 23 * HOUR);
    // Inserted when they were fresh.
    h.insert(entry(1, cv_api(), "Old", "/old", old), &limits(), old)
        .unwrap();
    h.insert(entry(2, cv_api(), "Kept", "/kept", kept), &limits(), kept)
        .unwrap();
    assert_eq!(h.count().unwrap(), 2);

    h.insert(entry(3, cv_api(), "New", "/new", NOW), &limits(), NOW)
        .unwrap();
    assert_eq!(h.get(id(1)).unwrap(), None, "31-day-old entry kept");
    assert!(
        h.get(id(2)).unwrap().is_some(),
        "entry inside 30 days removed"
    );
    assert_eq!(h.count().unwrap(), 2);
}

#[test]
fn retention_prune_after_reopen_drops_expired_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let old = NOW - 31 * DAY;
    let kept = NOW - (29 * DAY + 23 * HOUR);
    {
        let h = History::open(&path).unwrap();
        h.insert(entry(1, cv_api(), "Old", "/old", old), &limits(), old)
            .unwrap();
        h.insert(entry(2, cv_api(), "Kept", "/kept", kept), &limits(), kept)
            .unwrap();
    }
    let h = History::open(&path).unwrap();
    h.prune(NOW, &limits()).unwrap();
    assert_eq!(h.get(id(1)).unwrap(), None);
    assert!(h.get(id(2)).unwrap().is_some());
}

#[test]
fn retention_prune_applies_a_lower_max_entries() {
    let h = History::memory().unwrap();
    for i in 0..30u64 {
        h.insert(
            entry(100 + i, cv_api(), "Me", "/me", NOW - 100 + i as i64),
            &limits(),
            NOW,
        )
        .unwrap();
    }
    let lower = HistorySettings {
        max_entries: 10,
        ..limits()
    };
    assert_eq!(h.prune(NOW, &lower).unwrap(), 20);
    let ids: Vec<Id> = h
        .list(cv_api(), &query(None, 0))
        .unwrap()
        .entries
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert_eq!(ids, (120..130).rev().map(id).collect::<Vec<_>>());
}

#[test]
fn retention_removes_the_search_rows_of_pruned_entries() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let h = History::open(&path).unwrap();
    let old = NOW - 31 * DAY;
    h.insert(
        with_body(entry(1, cv_api(), "Old", "/old", old), b"zebra-quartz"),
        &limits(),
        old,
    )
    .unwrap();
    let fts_hits = || -> i64 {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.query_row(
            "SELECT count(*) FROM entry_fts WHERE entry_fts MATCH '\"zebra-quartz\"'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(names(&h, cv_api(), "zebra-quartz"), ["Old"]);
    assert_eq!(fts_hits(), 1);

    assert_eq!(h.prune(NOW, &limits()).unwrap(), 1);
    assert!(names(&h, cv_api(), "zebra-quartz").is_empty());
    assert_eq!(fts_hits(), 0, "search row of a pruned entry remains");
}

// ---- delete / clear / stats / revision / backup ----

#[test]
fn delete_and_clear_remove_entries_and_their_search_rows() {
    let h = History::memory().unwrap();
    seeded(&h);
    assert_eq!(h.delete(&[id(1), id(404)]).unwrap(), 1);
    assert_eq!(names(&h, cv_api(), "token"), ["Refresh token"]);

    assert_eq!(h.clear(Some(billing())).unwrap(), 1);
    assert!(names(&h, billing(), "token").is_empty());
    assert_eq!(h.count().unwrap(), 3);

    assert_eq!(h.clear(None).unwrap(), 3);
    assert_eq!(h.count().unwrap(), 0);
    assert!(names(&h, cv_api(), "refresh").is_empty());
}

#[test]
fn stats_count_entries_of_one_workspace() {
    let h = History::memory().unwrap();
    seeded(&h);
    let cv = h.stats(cv_api()).unwrap();
    assert_eq!(cv.entries, 4);
    assert!(cv.bytes > 0);
    assert_eq!(h.stats(billing()).unwrap().entries, 1);
    let empty = h.stats(id(123)).unwrap();
    assert_eq!(empty.entries, 0);
    assert_eq!(empty.bytes, 0);
}

#[test]
fn revision_moves_only_when_something_changed() {
    let h = History::memory().unwrap();
    let r0 = h.revision();

    h.insert(entry(1, cv_api(), "Me", "/me", NOW), &limits(), NOW)
        .unwrap();
    let r1 = h.revision();
    assert!(r1 > r0, "insert");
    assert_eq!(h.list(cv_api(), &query(None, 0)).unwrap().revision, r1);

    assert_eq!(h.delete(&[id(404)]).unwrap(), 0);
    assert_eq!(h.clear(Some(billing())).unwrap(), 0);
    assert_eq!(h.prune(NOW, &limits()).unwrap(), 0);
    assert_eq!(h.revision(), r1, "no-op changed the revision");

    h.insert(entry(2, cv_api(), "Me", "/me", NOW), &limits(), NOW)
        .unwrap();
    let r2 = h.revision();
    assert!(r2 > r1);
    assert_eq!(h.delete(&[id(2)]).unwrap(), 1);
    let r3 = h.revision();
    assert!(r3 > r2, "delete");

    let old = NOW - 40 * DAY;
    h.insert(entry(3, cv_api(), "Old", "/old", old), &limits(), old)
        .unwrap();
    let r4 = h.revision();
    assert_eq!(h.prune(NOW, &limits()).unwrap(), 1);
    let r5 = h.revision();
    assert!(r5 > r4, "prune");

    assert_eq!(h.clear(None).unwrap(), 1);
    assert!(h.revision() > r5, "clear");
}

#[test]
fn backup_to_writes_a_database_that_opens_with_the_same_entries() {
    let dir = tempfile::tempdir().unwrap();
    let h = History::open(&dir.path().join("history.sqlite")).unwrap();
    seeded(&h);
    let target = dir.path().join("copy").join("history.sqlite");
    std::fs::create_dir(target.parent().unwrap()).unwrap();
    h.backup_to(&target).unwrap();

    let copy = History::open(&target).unwrap();
    assert_eq!(copy.count().unwrap(), 5);
    assert_eq!(names(&copy, cv_api(), "token"), ["Refresh token", "Login"]);
    assert_eq!(copy.get(id(2)).unwrap(), h.get(id(2)).unwrap());
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .unwrap_or_else(|e| panic!("{path:?}: {e}"))
        .permissions()
        .mode()
        & 0o777
}

#[cfg(unix)]
#[test]
fn the_database_its_journal_files_and_a_copy_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.sqlite");
    drop(History::open(&db).unwrap());
    // A file left readable by an older version is tightened on open.
    std::fs::set_permissions(&db, std::fs::Permissions::from_mode(0o644)).unwrap();
    let h = History::open(&db).unwrap();
    seeded(&h);
    for name in ["history.sqlite", "history.sqlite-wal", "history.sqlite-shm"] {
        assert_eq!(mode(&dir.path().join(name)), 0o600, "{name}");
    }
    let copy = dir.path().join("copy.sqlite");
    h.backup_to(&copy).unwrap();
    assert_eq!(mode(&copy), 0o600, "copy");
}
