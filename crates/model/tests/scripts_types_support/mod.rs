//! JSON fixtures for `scripts_types`: a response view and a history entry written
//! before test results and script logs existed.

use serde_json::{Value, json};

pub const ID: &str = "01HZX3J8Q4M5N6P7R8S9T0V1W2";

pub fn response_view() -> Value {
    json!({
        "snapshot_id": ID,
        "previous_snapshot_id": null,
        "history_id": null,
        "source": {"type": "live"},
        "status": 200,
        "reason": "OK",
        "version": "HTTP/1.1",
        "url": "http://localhost/",
        "headers": [],
        "cookies": [],
        "size": {"headers": 0, "wire": 0, "body": 0},
        "timing": null,
        "redirects": [],
        "tls": null,
        "sent": null,
        "encoding": null,
        "body": {"len": 0, "mime": null, "is_text": true, "wire_len": null},
        "warnings": [],
    })
}

pub fn history_entry() -> Value {
    json!({
        "summary": {
            "id": ID,
            "workspace_id": ID,
            "request_id": ID,
            "request_name": "Get",
            "environment_id": null,
            "environment_name": null,
            "started_unix_ms": 0,
            "elapsed_us": null,
            "method": "GET",
            "url": "http://localhost/",
            "outcome": "completed",
            "status": 200,
            "reason": "OK",
            "error_code": null,
            "body_len": 0,
            "truncated": false,
            "redacted": false,
            "preview": "",
        },
        "parent_id": null,
        "request": {"id": ID, "name": "Get", "method": "GET", "url": "http://localhost/"},
        "sent": null,
        "request_body": {"type": "none"},
        "response": null,
        "warnings": [],
    })
}
