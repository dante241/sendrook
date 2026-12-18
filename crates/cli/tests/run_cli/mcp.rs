//! `sendrook mcp`, black-box through the binary. The tests are the CLI `mcp` suite of
//! the acceptance binary, compiled into this binary with its fixture from their files
//! (not copied), so `--test run_cli mcp::` runs them without the `acceptance` feature:
//! `acceptance::ac22_*` with the fixture `support`.

#[path = "../acceptance_m5a/m12b/support.rs"]
mod support;

#[path = "../acceptance_m5a/m12b/cli.rs"]
mod acceptance;

/// The MCP server off: whatever listens on its port never hears from the CLI.
mod disabled {
    use std::io::Read;
    use std::net::TcpListener;

    use serde_json::json;

    use super::support::{Fx, initialize, lines, must, notification, parsed, rpc};

    #[test]
    fn server_off_never_sends_the_token_to_the_port_and_serves_the_fallback() {
        let fx = Fx::new(false);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let snap = fx.w_engine.user_settings_snapshot();
        let mut settings = snap.settings;
        settings.mcp_server.enabled = false;
        settings.mcp_server.port = listener.local_addr().unwrap().port();
        must(
            fx.w_engine
                .set_user_settings_checked(settings, snap.revision),
        );
        let input = [
            initialize(1, "2025-06-18"),
            notification("notifications/initialized", json!({})),
            rpc(2, "tools/list", json!({})),
        ];
        let out = fx
            .sendrook()
            .arg("mcp")
            .arg(&fx.w)
            .write_stdin(lines(&input))
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{err}");
        assert!(err.contains("Serving read-only tools for"), "{err}");
        let got = parsed(&String::from_utf8_lossy(&out.stdout));
        assert_eq!(got.len(), 2, "{got:?}\n{err}");
        assert_eq!(got[1]["result"]["tools"].as_array().unwrap().len(), 4);
        listener.set_nonblocking(true).unwrap();
        let mut heard = Vec::new();
        while let Ok((mut stream, _)) = listener.accept() {
            stream.set_nonblocking(true).unwrap();
            let _ = stream.read_to_end(&mut heard);
        }
        let heard = String::from_utf8_lossy(&heard).to_ascii_lowercase();
        assert!(!heard.contains("authorization"), "{heard}");
    }
}
