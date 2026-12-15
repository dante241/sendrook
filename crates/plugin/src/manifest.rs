//! Plugin manifest: `plugin.json` or the `sendrook-plugin` custom section.

use sendrook_model::{PLUGIN_ABI, PLUGIN_SCHEMA, PluginManifest};

use crate::{
    MANIFEST_LIMIT, MANIFEST_SECTION, PluginError, RESERVED_PREFIXES, THEME_LIMIT, glob_valid,
};

/// Parses and checks a manifest; the first failed check wins. A failure names
/// the field path in `reason` (`"json"` for syntax, missing keys or wrong types).
pub fn parse_manifest(bytes: &[u8], file: &str) -> Result<PluginManifest, PluginError> {
    let size = bytes.len() as u64;
    if size > MANIFEST_LIMIT {
        return Err(PluginError::TooLarge {
            file: file.to_owned(),
            bytes: size,
            max: MANIFEST_LIMIT,
        });
    }
    let invalid = |reason: String| PluginError::ManifestInvalid {
        file: file.to_owned(),
        reason,
    };
    let manifest: PluginManifest =
        serde_json::from_slice(bytes).map_err(|_| invalid("json".to_owned()))?;
    if manifest.schema != PLUGIN_SCHEMA {
        return Err(invalid("schema".to_owned()));
    }
    if manifest.abi != PLUGIN_ABI {
        return Err(PluginError::AbiUnsupported { abi: manifest.abi });
    }
    if !id_valid(&manifest.id) {
        return Err(invalid("id".to_owned()));
    }
    if manifest.name.trim().is_empty() {
        return Err(invalid("name".to_owned()));
    }
    let permissions = &manifest.permissions;
    if let Some(network) = &permissions.network
        && let Some(i) = network.hosts.iter().position(|h| !glob_valid(h))
    {
        return Err(invalid(format!("permissions.network.hosts[{i}]")));
    }
    if let Some(variables) = &permissions.variables
        && !prefix_valid(&variables.prefix)
    {
        return Err(invalid("permissions.variables.prefix".to_owned()));
    }
    let provides = &manifest.provides;
    if let Some(i) = provides.functions.iter().position(|f| !function_valid(f)) {
        return Err(invalid(format!("provides.functions[{i}]")));
    }
    if let Some(i) = provides
        .auth
        .iter()
        .position(|a| a.auth_type.trim().is_empty())
    {
        return Err(invalid(format!("provides.auth[{i}].type")));
    }
    if let Some(i) = provides.themes.iter().position(|theme| {
        serde_json::to_vec(theme).map_or(true, |bytes| bytes.len() as u64 > THEME_LIMIT)
    }) {
        return Err(invalid(format!("provides.themes[{i}]")));
    }
    Ok(manifest)
}

/// The first `sendrook-plugin` custom section of `wasm`, if any.
pub fn embedded_manifest(wasm: &[u8]) -> Result<Option<Vec<u8>>, PluginError> {
    for payload in wasmparser::Parser::new(0).parse_all(wasm) {
        let payload = payload.map_err(|e| PluginError::InvalidModule {
            reason: e.to_string(),
        })?;
        if let wasmparser::Payload::CustomSection(section) = payload
            && section.name() == MANIFEST_SECTION
        {
            return Ok(Some(section.data().to_vec()));
        }
    }
    Ok(None)
}

/// `^[a-z0-9][a-z0-9-]{0,63}$`
fn id_valid(id: &str) -> bool {
    let bytes = id.as_bytes();
    let lower_digit = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    bytes.first().is_some_and(lower_digit)
        && bytes.len() <= 64
        && bytes.iter().all(|b| lower_digit(b) || *b == b'-')
}

/// `^[a-z][a-z0-9_]{0,31}$` and not reserved.
fn prefix_valid(prefix: &str) -> bool {
    let bytes = prefix.as_bytes();
    bytes.first().is_some_and(u8::is_ascii_lowercase)
        && bytes.len() <= 32
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
        && !RESERVED_PREFIXES.contains(&prefix)
}

/// `^[a-z][a-z0-9_]*\.[A-Za-z][A-Za-z0-9_]*$`
fn function_valid(name: &str) -> bool {
    let Some((namespace, function)) = name.split_once('.') else {
        return false;
    };
    let word = |s: &str, first: fn(&u8) -> bool, rest: fn(&u8) -> bool| {
        let bytes = s.as_bytes();
        bytes.first().is_some_and(first) && bytes.iter().skip(1).all(rest)
    };
    word(namespace, u8::is_ascii_lowercase, |b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_'
    }) && word(function, u8::is_ascii_alphabetic, |b| {
        b.is_ascii_alphanumeric() || *b == b'_'
    })
}

#[cfg(test)]
mod tests;
