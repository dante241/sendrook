//! Settings layers (user → workspace → … → request), the user settings with their
//! revision, and per-checkout local state.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, PoisonError};

use sendrook_model::{
    FileChangePolicy, HistoryLimitError, Id, Item, LocalState, RequestSettings, SettingsExplain,
    SettingsLevel, SettingsSnapshot, SettingsTarget, UserSettings, WindowLocalState, explain,
};
use sendrook_workspace::WorkspaceError;

use crate::ops::node_fields;
use crate::{Engine, EngineError, EngineShared, Session};

/// The user settings of the process, the revision of their last accepted change and
/// why the settings file did not load (defaults are in use then).
#[derive(Debug, Default)]
pub(crate) struct SettingsState(Mutex<UserState>);

#[derive(Debug, Default)]
struct UserState {
    settings: UserSettings,
    revision: u64,
    load_error: Option<EngineError>,
}

impl SettingsState {
    pub(crate) fn loaded(settings: UserSettings, load_error: Option<EngineError>) -> Self {
        SettingsState(Mutex::new(UserState {
            settings,
            revision: 0,
            load_error,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, UserState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn error(&self) -> Option<EngineError> {
        self.lock().load_error.as_ref().map(copy_load_error)
    }
}

impl EngineShared {
    pub(crate) fn recent_workspaces(&self) -> Vec<String> {
        self.settings.lock().settings.recent_workspaces.clone()
    }

    pub(crate) fn file_change(&self) -> FileChangePolicy {
        self.settings.lock().settings.file_change
    }

    pub(crate) fn user_settings(&self) -> UserSettings {
        self.settings.lock().settings.clone()
    }

    /// Applies `f` (a change of `recent_workspaces` or `trusted_workspaces`) to the user
    /// settings and saves the settings; a settings file that did not load is kept as is
    /// for the user to fix.
    pub(crate) fn edit_recent(
        &self,
        f: impl FnOnce(&mut UserSettings),
    ) -> Result<SettingsSnapshot, EngineError> {
        let mut state = self.settings.lock();
        let mut settings = state.settings.clone();
        f(&mut settings);
        if let (Some(file), None) = (&self.options.settings_path, &state.load_error) {
            save_user_settings(file, &settings)?;
        }
        state.settings = settings;
        state.revision += 1;
        Ok(SettingsSnapshot {
            settings: state.settings.clone(),
            revision: state.revision,
        })
    }
}

/// A copy of an error [`Engine::load_user_settings`] returns.
fn copy_load_error(e: &EngineError) -> EngineError {
    match e {
        EngineError::SettingsParse { path, line, column } => EngineError::SettingsParse {
            path: path.clone(),
            line: *line,
            column: *column,
        },
        EngineError::Workspace(WorkspaceError::Io { path, source }) => WorkspaceError::Io {
            path: path.clone(),
            source: io::Error::new(source.kind(), source.to_string()),
        }
        .into(),
        EngineError::InvalidHistoryLimit { field, min, max } => EngineError::InvalidHistoryLimit {
            field: field.clone(),
            min: *min,
            max: *max,
        },
        other => EngineError::Internal(other.to_string()),
    }
}

/// `settings.invalid_history_limit` for `e`.
pub(crate) fn limit_error(e: HistoryLimitError) -> EngineError {
    EngineError::InvalidHistoryLimit {
        field: e.field.to_owned(),
        min: e.min,
        max: e.max,
    }
}

type Layer = (SettingsLevel, String, RequestSettings);

/// Layers from the user's defaults down to `target`, lowest priority first;
/// a request with a draft contributes the draft's settings.
fn layers(
    s: &Session,
    target: SettingsTarget,
    user: RequestSettings,
) -> Result<Vec<Layer>, EngineError> {
    let ws = &s.workspace;
    let mut layers = vec![
        (SettingsLevel::User, String::new(), user),
        (
            SettingsLevel::Workspace,
            ws.name.clone(),
            ws.settings.clone(),
        ),
    ];
    if let SettingsTarget::Item(id) = target {
        let chain = ws
            .collections
            .iter()
            .find_map(|c| {
                let top = vec![(
                    SettingsLevel::Collection(c.id),
                    c.name.clone(),
                    c.settings.clone(),
                )];
                if c.id == id {
                    Some(top)
                } else {
                    chain_in(&c.items, id, top)
                }
            })
            .ok_or(EngineError::NotFound(id))?;
        layers.extend(chain);
        if let (Some(draft), Some(last)) = (s.drafts.0.get(&id), layers.last_mut()) {
            last.2 = draft.request.settings.clone();
        }
    }
    Ok(layers)
}

/// `path` extended down to node `id` among `items`.
fn chain_in(items: &[Item], id: Id, path: Vec<Layer>) -> Option<Vec<Layer>> {
    items.iter().find_map(|item| {
        let mut path = path.clone();
        match item {
            Item::Request(r) if r.id == id => {
                path.push((
                    SettingsLevel::Request(r.id),
                    r.name.clone(),
                    r.settings.clone(),
                ));
                Some(path)
            }
            Item::Request(_) => None,
            Item::Folder(f) => {
                path.push((
                    SettingsLevel::Folder(f.id),
                    f.name.clone(),
                    f.settings.clone(),
                ));
                if f.id == id {
                    Some(path)
                } else {
                    chain_in(&f.items, id, path)
                }
            }
        }
    })
}

/// The user's language: the settings' one, else the system locale.
pub(crate) fn user_lang(engine: &Engine) -> String {
    engine
        .user_settings()
        .language
        .or_else(sys_locale::get_locale)
        .unwrap_or_default()
}

impl Engine {
    /// The user's language (the settings' one, else the system locale), for a
    /// `Translator` of reports and pages the user reads.
    pub fn user_lang(&self) -> String {
        user_lang(self)
    }

    /// Sets the settings stored on `target` and explains the result.
    pub async fn set_settings(
        &self,
        target: SettingsTarget,
        settings: RequestSettings,
    ) -> Result<SettingsExplain, EngineError> {
        let mut s = self.session().await?;
        self.commit(&mut s, |ws| {
            match target {
                SettingsTarget::Workspace => ws.settings = settings.clone(),
                SettingsTarget::Item(id) => {
                    *node_fields(ws, id).ok_or(EngineError::NotFound(id))?.1 = settings.clone();
                }
            }
            Ok(())
        })
        .await?;
        if let SettingsTarget::Item(id) = target
            && let Some(draft) = s.drafts.0.get_mut(&id)
        {
            draft.request.settings = settings;
        }
        Ok(explain(&layers(&s, target, self.user_settings().defaults)?))
    }

    /// Effective settings of `target` and where each value comes from.
    pub async fn settings_explain(
        &self,
        target: SettingsTarget,
    ) -> Result<SettingsExplain, EngineError> {
        let user = self.user_settings().defaults;
        Ok(explain(&layers(&*self.session().await?, target, user)?))
    }

    pub async fn local_state(&self) -> Result<LocalState, EngineError> {
        let root = self.session().await?.root.clone();
        Ok(self
            .blocking(move || sendrook_workspace::read_local(&root))
            .await??)
    }

    pub async fn set_local_state(&self, s: LocalState) -> Result<(), EngineError> {
        let root = self.session().await?.root.clone();
        Ok(self
            .blocking(move || sendrook_workspace::write_local(&root, &s))
            .await??)
    }

    /// Settings file at `path`; a missing file gives the defaults.
    pub fn load_user_settings(path: &Path) -> Result<UserSettings, EngineError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(UserSettings::default()),
            Err(source) => {
                return Err(WorkspaceError::Io {
                    path: path.to_path_buf(),
                    source,
                }
                .into());
            }
        };
        serde_json::from_slice(&bytes).map_err(|e| EngineError::SettingsParse {
            path: path.to_path_buf(),
            line: e.line(),
            column: e.column(),
        })
    }

    pub fn user_settings(&self) -> UserSettings {
        self.shared.settings.lock().settings.clone()
    }

    pub fn user_settings_snapshot(&self) -> SettingsSnapshot {
        let state = self.shared.settings.lock();
        SettingsSnapshot {
            settings: state.settings.clone(),
            revision: state.revision,
        }
    }

    /// Replaces the user settings when `expected_revision` is the current one: writes the
    /// settings file (if any), then bumps the revision; else `settings.stale_revision`.
    /// History limits out of range are refused (`settings.invalid_history_limit`);
    /// changed limits apply to the next write at once and prune the history in the
    /// background (`history_idle` returns once that is done). The installed plugins
    /// are kept as they are: only the `plugin_*` methods change them.
    pub fn set_user_settings_checked(
        &self,
        mut settings: UserSettings,
        expected_revision: u64,
    ) -> Result<SettingsSnapshot, EngineError> {
        let mut state = self.shared.settings.lock();
        if state.revision != expected_revision {
            return Err(EngineError::StaleRevision);
        }
        settings.plugins.clone_from(&state.settings.plugins);
        settings.history.validate().map_err(limit_error)?;
        let idle = settings.ai.stream_idle_timeout_sec;
        if !(1..=3600).contains(&idle) {
            return Err(EngineError::AiTimeoutInvalid {
                secs: idle.to_string(),
            });
        }
        if let Some(path) = &self.shared.options.settings_path {
            save_user_settings(path, &settings)?;
        }
        let limits = (state.settings.history != settings.history).then(|| settings.history.clone());
        state.load_error = None;
        state.settings = settings;
        state.revision += 1;
        // Under the settings lock, so concurrent changes put their limits in that order.
        if let (Some(limits), Some(history)) = (limits, self.shared.history_state()) {
            history.set_limits(&self.handle, limits);
        }
        Ok(SettingsSnapshot {
            settings: state.settings.clone(),
            revision: state.revision,
        })
    }

    /// Records `path` as the most recent workspace; a settings file that did not load is
    /// kept as is for the user to fix.
    pub fn add_recent(&self, path: &str) -> Result<SettingsSnapshot, EngineError> {
        self.shared.edit_recent(|s| s.push_recent(path))
    }

    /// Tabs of the window `key` in the open workspace's `local.yaml` (legacy tabs
    /// read as `main`); an unknown key gives empty state.
    pub async fn window_local(&self, key: &str) -> Result<WindowLocalState, EngineError> {
        let mut local = self.local_state().await?;
        local.migrate_legacy();
        Ok(local.windows.remove(key).unwrap_or_default())
    }

    /// Replaces only the entry of window `key`.
    pub async fn set_window_local(
        &self,
        key: &str,
        state: WindowLocalState,
    ) -> Result<(), EngineError> {
        self.write_window(key, Some(state)).await
    }

    /// Drops the entry of window `key`; a missing key is not an error and writes nothing.
    pub async fn remove_window_local(&self, key: &str) -> Result<(), EngineError> {
        self.write_window(key, None).await
    }

    /// Sets (`Some`) or removes (`None`) window `key` in `local.yaml`; the write also
    /// migrates legacy tabs and, first time in a fresh registry session, drops every
    /// other window but `main`. The session lock serializes concurrent windows.
    async fn write_window(
        &self,
        key: &str,
        entry: Option<WindowLocalState>,
    ) -> Result<(), EngineError> {
        let s = self.session().await?;
        let (root, key) = (s.root.clone(), key.to_owned());
        let prune = self.prune_windows.load(Ordering::Relaxed);
        let wrote = self
            .blocking(move || {
                let mut local = sendrook_workspace::read_local(&root)?;
                if entry.is_none() && !local.windows.contains_key(&key) {
                    return Ok(false);
                }
                local.migrate_legacy();
                if prune {
                    local.windows.retain(|k, _| k == "main");
                }
                match entry {
                    Some(mut state) => {
                        if let Some(stored) = local.windows.remove(&key) {
                            keep_unknown_fields(&mut state, stored);
                        }
                        local.windows.insert(key, state)
                    }
                    None => local.windows.remove(&key),
                };
                sendrook_workspace::write_local(&root, &local)?;
                Ok::<_, EngineError>(true)
            })
            .await??;
        if wrote {
            self.prune_windows.store(false, Ordering::Relaxed);
        }
        drop(s);
        Ok(())
    }
}

/// Carries the unknown fields of the `stored` window entry (and of its tabs, matched
/// by tab id) into `state` wherever `state` has none, so a newer version's fields
/// survive a write from this one.
fn keep_unknown_fields(state: &mut WindowLocalState, mut stored: WindowLocalState) {
    if state.extra.is_empty() {
        state.extra = stored.extra;
    }
    for tab in state.tabs.iter_mut().filter(|t| t.extra.is_empty()) {
        if let Some(old) = stored.tabs.iter_mut().find(|o| o.tab_id == tab.tab_id) {
            tab.extra = std::mem::take(&mut old.extra);
        }
    }
}

/// Writes `s` to `path` atomically.
pub(crate) fn save_user_settings(path: &Path, s: &UserSettings) -> Result<(), EngineError> {
    let bytes = serde_json::to_vec_pretty(s).map_err(|e| EngineError::Internal(e.to_string()))?;
    Ok(sendrook_workspace::write_atomic(path, &bytes)?)
}
