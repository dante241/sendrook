//! Secret commands over IPC, limited to the validation path that never reaches
//! the secret store (the app has no store seam; see the header of main.rs).

use serde_json::json;

use crate::m3b::{code, files, harness, set_globals, var, workspace};

#[test]
fn ac02_c_secret_set_on_non_secret_row_is_not_secret() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    set_globals(&h.main, json!([var("who", "global")]));
    let before = files(&ws.root());
    for key in ["who", "missing"] {
        let e = h.err(
            "secret_set",
            json!({ "scope": { "type": "globals" }, "key": key, "value": "s3cr3t" }),
        );
        assert_eq!(code(&e), "secret.not_secret", "{key}: {e}");
        // Error contract is ErrorInfo { code, message, detail } (M1 AC-24.d; detail =
        // EngineError::args()); the UI's IpcError uses `detail` too.
        assert_eq!(e["detail"]["key"], key, "{e}");
        assert!(!e.to_string().contains("s3cr3t"), "value leaked: {e}");
    }
    assert_eq!(files(&ws.root()), before, "workspace files unchanged");
}
