//! `RequestKind` mention counts in `session.rs` / `send.rs` may only go down.
//!
//! Protocol differences are read through `RequestKind::capabilities()`, so a new
//! `RequestKind::` mention in these two files is a step back. Lower a pin when
//! the count drops.

use std::path::Path;

/// `RequestKind::` mentions in the production code of `crates/engine/src/session.rs`,
/// measured once MQTT moved to its protocol crate (baseline 17).
const PIN_SESSION: usize = 9;
/// `RequestKind::` mentions in the production code of `crates/engine/src/send.rs`,
/// measured after the capability sweep (baseline 17).
const PIN_SEND: usize = 7;

/// Occurrences of `RequestKind::` in the code of `src`, leaving out comments, string
/// literals and `#[cfg(test)] mod … { }` blocks.
fn kind_refs(src: &str) -> usize {
    let code = crate::cycles::strip_comments(src);
    let mut prod = String::with_capacity(code.len());
    let mut rest = code.as_str();
    while let Some(at) = rest.find("#[cfg(test)]") {
        prod.push_str(&rest[..at]);
        let after = &rest[at + "#[cfg(test)]".len()..];
        let trimmed = after.trim_start();
        let is_mod = trimmed.starts_with("mod ") || trimmed.starts_with("pub mod ");
        match (is_mod, trimmed.find('{')) {
            (true, Some(open)) => {
                let body = &trimmed[open..];
                let mut depth = 0usize;
                let mut end = body.len();
                for (i, c) in body.char_indices() {
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = i + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                rest = &body[end..];
            }
            _ => rest = after,
        }
    }
    prod.push_str(rest);
    prod.matches("RequestKind::").count()
}

/// The ratchet verdict for one file.
fn check(file: &str, count: usize, pin: usize) -> Result<(), String> {
    if count > pin {
        Err(format!(
            "{file}: RequestKind:: count went up ({count} > pin {pin}); use kind.capabilities()"
        ))
    } else if count < pin {
        Err(format!(
            "{file}: RequestKind:: count is {count} < pin {pin}; lower the pin"
        ))
    } else {
        Ok(())
    }
}

fn engine_src(file: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn ac06_g_request_kind_ratchet() {
    const { assert!(PIN_SESSION <= 15) };
    const { assert!(PIN_SEND <= 15) };
    let failures: Vec<String> = [("session.rs", PIN_SESSION), ("send.rs", PIN_SEND)]
        .into_iter()
        .filter_map(|(file, pin)| check(file, kind_refs(&engine_src(file)), pin).err())
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ac06_g_ratchet_rejects_tampered_counts() {
    for pin in [PIN_SESSION, PIN_SEND] {
        assert!(check("f.rs", pin, pin).is_ok());
        let up = check("f.rs", pin + 1, pin).expect_err("pin + 1 must fail");
        assert!(up.contains("count went up"), "{up}");
        let down = check("f.rs", pin - 1, pin).expect_err("pin - 1 must fail");
        assert!(down.contains("lower the pin"), "{down}");
    }
    // Mentions inside a `#[cfg(test)] mod` do not count; production ones do.
    let src = "fn a(k: RequestKind) -> bool { k == RequestKind::Sse }\n\
               #[cfg(test)]\nmod tests {\n    fn t() { let _ = RequestKind::Http; if true { RequestKind::Mqtt; } }\n}\n\
               fn b() { let _ = RequestKind::Grpc; }\n";
    assert_eq!(kind_refs(src), 2);
    let tampered = format!("{src}fn c() {{ let _ = RequestKind::Mcp; }}\n");
    assert_eq!(kind_refs(&tampered), 3);
    // Mentions inside comments do not count.
    let commented = format!(
        "{src}// RequestKind::Sse is receive-only\n/// See `RequestKind::Http`.\n/* RequestKind::Mqtt */\n"
    );
    assert_eq!(kind_refs(&commented), 2);
}
