use std::sync::Arc;

use super::config;
use crate::{Alpn, SendOptions, TlsConfigs};

fn cached(configs: &TlsConfigs) -> usize {
    configs.0.lock().unwrap().len()
}

#[test]
fn two_tls_caches_are_independent() {
    let a = TlsConfigs::default();
    let b = TlsConfigs::default();

    let first = config(&a, false, None, &[], Alpn::H2H1).unwrap();
    let again = config(&a, false, None, &[], Alpn::H2H1).unwrap();
    assert!(
        Arc::ptr_eq(&first, &again),
        "same cache, same inputs: reused"
    );
    assert_eq!(cached(&a), 1);
    assert_eq!(cached(&b), 0, "b must not see a's entry");

    let other = config(&b, false, None, &[], Alpn::H2H1).unwrap();
    assert!(
        !Arc::ptr_eq(&first, &other),
        "b builds its own config instead of reusing a's"
    );
    assert_eq!(cached(&a), 1);
    assert_eq!(cached(&b), 1);
}

#[test]
fn tls_cache_stays_within_32_entries() {
    let dir = std::env::temp_dir().join(format!("sendrook-tls-cap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let configs = TlsConfigs::default();
    let mut peak = 0;
    for i in 0..33 {
        let cert = rcgen::generate_simple_self_signed(vec![format!("host{i}.test")]).unwrap();
        let path = dir.join(format!("root{i}.pem"));
        std::fs::write(&path, cert.cert.pem()).unwrap();
        config(&configs, true, None, &[path], Alpn::H2H1).unwrap();
        let len = cached(&configs);
        assert!(len <= 32, "cache grew to {len} entries");
        peak = peak.max(len);
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(peak, 32, "up to 32 distinct configs are kept");
}

#[test]
fn send_options_carry_a_tls_cache_hidden_from_debug() {
    let opts = SendOptions::default();
    let tls: &Arc<TlsConfigs> = &opts.tls;
    assert_eq!(cached(tls), 0);
    assert!(!format!("{opts:?}").contains("tls"));
}
