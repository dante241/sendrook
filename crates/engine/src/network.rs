//! Transport options of a send: trusted CAs, proxy, client certificates and the
//! clock/entropy of per-hop auth.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use sendrook_http::{HopClock, HopEntropy, SendOptions};
use sendrook_model::UserSettings;

use crate::{Engine, EngineError};

/// The [`SendOptions`] of a send under `user` settings.
pub(crate) fn send_options(
    engine: &Engine,
    user: &UserSettings,
) -> Result<SendOptions, EngineError> {
    let shared = &engine.shared.options;
    Ok(SendOptions {
        extra_roots: user.ca_cert_path.iter().map(PathBuf::from).collect(),
        auth_clock: shared.auth_clock.clone().map(HopClock),
        auth_cnonce: shared
            .auth_entropy
            .clone()
            .map(|e| HopEntropy(Arc::new(move || hex(&e(16))))),
        ..SendOptions::default()
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}
