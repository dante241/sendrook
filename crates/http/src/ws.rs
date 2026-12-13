//! WebSocket (RFC 6455) limits and the handshake accept key.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Largest message a session reads or writes.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Largest single frame a session reads.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// `Sec-WebSocket-Accept` for the `Sec-WebSocket-Key` `key`: base64(SHA-1(key + GUID)).
pub fn accept_key(key: &str) -> String {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    ctx.update(key.as_bytes());
    ctx.update(GUID.as_bytes());
    STANDARD.encode(ctx.finish())
}
