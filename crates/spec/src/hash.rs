//! Stable FNV-1a hashes of spec bytes and sync field groups.

use serde_json::Value;

const OFFSET: u64 = 0xcbf29ce484222325;
const PRIME: u64 = 0x100000001b3;

/// 64-bit FNV-1a of `bytes`.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(OFFSET, |h, b| (h ^ u64::from(*b)).wrapping_mul(PRIME))
}

/// 16 lowercase hex digits of `fnv1a64` over the compact JSON of `value`.
pub fn group_hash(value: &Value) -> String {
    let json = serde_json::to_string(value).expect("json value");
    format!("{:016x}", fnv1a64(json.as_bytes()))
}

#[cfg(test)]
mod tests;
