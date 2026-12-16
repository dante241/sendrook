//! Importer plugins: asked only when no built-in format reads a source.

use sendrook_import::Imported;
use sendrook_model::{Collection, Diagnostic, Environment, PluginRef};
use serde_json::Value;

use super::call::{EngineHost, call};
use super::{Export, IMPORT_TEXT_LIMIT, InstalledEntry};
use crate::{CancellationToken, Engine, EngineError};

/// What an importer plugin read: the plugin and its importer, and the content.
pub(crate) type PluginRead = (PluginRef, Imported);

/// The `collections`, `environments` and `warnings` of an `sr_import_parse` output.
type Parsed = (Vec<Collection>, Vec<Environment>, Vec<Diagnostic>);

/// The enabled plugins with an importer, by id (a tie in score goes to the first).
pub(crate) fn importers(engine: &Engine) -> Vec<InstalledEntry> {
    let mut plugins = engine.shared.plugins.enabled();
    plugins.retain(|e| !e.manifest.provides.importers.is_empty());
    plugins.sort_by(|a, b| a.installed.id.cmp(&b.installed.id));
    plugins
}

/// The label of the first importer of `entry` whose extensions fit `file_name` (case
/// insensitive); every importer fits an empty name (pasted text).
fn fitting<'a>(entry: &'a InstalledEntry, file_name: &str) -> Option<&'a str> {
    let name = file_name.to_lowercase();
    (entry.manifest.provides.importers.iter())
        .find(|i| {
            name.is_empty() || (i.extensions.iter()).any(|x| name.ends_with(&x.to_lowercase()))
        })
        .map(|i| i.label.as_str())
}

/// Asks the fitting importers of `plugins` (from [`importers`]) about `bytes` and has
/// the highest score above 0 parse them; `None` when the bytes are not UTF-8, longer
/// than [`IMPORT_TEXT_LIMIT`], or nobody claims them.
pub(crate) async fn read(
    engine: &Engine,
    plugins: &[InstalledEntry],
    bytes: &[u8],
    file_name: &str,
) -> Option<Result<PluginRead, EngineError>> {
    let asked: Vec<(&InstalledEntry, &str)> = (plugins.iter())
        .filter_map(|e| Some((e, fitting(e, file_name)?)))
        .collect();
    if asked.is_empty() || bytes.len() > IMPORT_TEXT_LIMIT {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let input = serde_json::json!({"file_name": file_name, "text": text}).to_string();
    let mut best: Option<(u64, &InstalledEntry, &str)> = None;
    for (entry, label) in asked {
        let output = match ask(engine, entry, Export::ImportDetect, &input).await {
            Ok(output) => output,
            Err(e) => return Some(Err(e)),
        };
        let score = output.get("score").and_then(Value::as_u64).unwrap_or(0);
        if score > 0 && best.is_none_or(|(top, ..)| score > top) {
            best = Some((score, entry, label));
        }
    }
    let (_, entry, label) = best?;
    Some(parse(engine, entry, &input).await.map(|imported| {
        let plugin = PluginRef {
            id: entry.installed.id.clone(),
            label: label.to_owned(),
        };
        (plugin, imported)
    }))
}

/// `sr_import_parse` of `entry`, strictly typed.
async fn parse(
    engine: &Engine,
    entry: &InstalledEntry,
    input: &str,
) -> Result<Imported, EngineError> {
    let mut output = ask(engine, entry, Export::ImportParse, input).await?;
    let mut take = |key: &str| output.get_mut(key).map_or(Value::Null, Value::take);
    let fields = Value::Array(vec![
        take("collections"),
        take("environments"),
        take("warnings"),
    ]);
    let (collections, environments, warnings): Parsed =
        serde_json::from_value(fields).map_err(|e| EngineError::PluginAbi {
            plugin: entry.installed.id.clone(),
            reason: e.to_string(),
        })?;
    Ok(Imported {
        collections,
        environments,
        warnings,
        ..Imported::default()
    })
}

/// Runs `export` of `entry` with `input`; its JSON output.
async fn ask(
    engine: &Engine,
    entry: &InstalledEntry,
    export: Export,
    input: &str,
) -> Result<Value, EngineError> {
    let id = &entry.installed.id;
    let host = EngineHost::new(entry, None);
    let input = input.as_bytes().to_vec();
    let cancel = CancellationToken::new();
    // Plugin log lines are dropped: a detect/import has no console or history, so no `cap_logs`.
    let (output, _) = call(engine, id, export, input, host, &cancel).await?;
    serde_json::from_slice(&output).map_err(|e| EngineError::PluginAbi {
        plugin: id.clone(),
        reason: e.to_string(),
    })
}
