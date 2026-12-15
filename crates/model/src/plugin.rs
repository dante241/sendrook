//! WASM plugins: manifest, install state and the catalog the UI shows.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Diagnostic, Extra, SettingsSnapshot};

/// `schema` of a plugin manifest.
pub const PLUGIN_SCHEMA: &str = "sendrook.plugin/1";
/// Plugin interface (ABI) version this build runs.
pub const PLUGIN_ABI: u32 = 1;

/// `Auth::Plugin`: auth computed by an auth type of a plugin; `fields` are the
/// type's inputs by key (templates allowed).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginAuth {
    pub plugin: String,
    pub auth_type: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// The importer plugin that read an import source (`ImportFormat::Plugin`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginRef {
    pub id: String,
    pub label: String,
}

/// One input field of a plugin auth type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginField {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub secret: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginAuthType {
    #[serde(rename = "type")]
    pub auth_type: String,
    pub label: String,
    #[serde(default)]
    pub fields: Vec<PluginField>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginImporter {
    pub label: String,
    #[serde(default)]
    pub extensions: Vec<String>,
}

/// What a plugin adds; `themes` are inline theme files.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginProvides {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub auth: Vec<PluginAuthType>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub functions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub importers: Vec<PluginImporter>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub themes: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NetworkPermission {
    pub hosts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct VariablesPermission {
    pub prefix: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SecretsPermission {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Permissions a manifest asks for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginPermissions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<NetworkPermission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<VariablesPermission>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secrets: Option<SecretsPermission>,
}

/// `plugin.json` / the `sendrook-plugin` section; unknown keys kept in `extra`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginManifest {
    pub schema: String,
    pub abi: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default)]
    pub provides: PluginProvides,
    #[serde(default)]
    pub permissions: PluginPermissions,
    #[serde(flatten)]
    pub extra: Extra,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PluginStatus {
    New,
    Enabled,
    Disabled,
}

/// Permissions the user granted (or a manifest requests).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginGrants {
    pub network: bool,
    pub variables: bool,
    pub secrets: bool,
}

/// One installed plugin as `settings.json` records it; `source` is the
/// canonical absolute path it was installed from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct InstalledPlugin {
    pub id: String,
    pub version: String,
    pub sha256: String,
    pub status: PluginStatus,
    pub grants: PluginGrants,
    pub source: String,
    pub installed_unix_ms: u64,
}

/// An installed plugin as the Extensions window shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginInfo {
    pub installed: InstalledPlugin,
    pub manifest: PluginManifest,
    pub file: String,
    pub source_display: String,
    pub requested: PluginGrants,
    pub theme_ids: Vec<String>,
}

/// An auth type of an enabled plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginAuthTypeInfo {
    pub plugin: String,
    pub plugin_name: String,
    pub auth_type: String,
    pub label: String,
    pub fields: Vec<PluginField>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginLimitsInfo {
    pub timeout_ms: u64,
    pub memory_bytes: u64,
}

/// Installed plugins and what the enabled ones provide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginCatalog {
    pub plugins: Vec<PluginInfo>,
    pub auth_types: Vec<PluginAuthTypeInfo>,
    pub functions: Vec<String>,
    pub limits: PluginLimitsInfo,
    pub warnings: Vec<Diagnostic>,
}

/// The installed version a preview would replace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginReplaces {
    pub id: String,
    pub version: String,
    pub widens: bool,
}

/// A plugin file or folder checked before install.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginPreview {
    pub manifest: PluginManifest,
    pub file: String,
    pub sha256: String,
    pub requested: PluginGrants,
    pub replaces: Option<PluginReplaces>,
    pub warnings: Vec<Diagnostic>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PluginRemoved {
    pub warnings: Vec<Diagnostic>,
    pub settings: Option<SettingsSnapshot>,
}

#[cfg(test)]
mod tests;
