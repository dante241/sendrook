//! Settings layers (user → workspace → … → request) and per-checkout local state.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::PoisonError;

use sendrook_model::{
    Id, Item, LocalState, RequestSettings, SettingsExplain, SettingsLevel, SettingsTarget,
    UserSettings, explain,
};
use sendrook_workspace::WorkspaceError;

use crate::ops::node_fields;
use crate::{Engine, EngineError, Session};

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

impl Engine {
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

    /// Writes `s` to `path` atomically.
    pub fn save_user_settings(path: &Path, s: &UserSettings) -> Result<(), EngineError> {
        let bytes =
            serde_json::to_vec_pretty(s).map_err(|e| EngineError::Internal(e.to_string()))?;
        Ok(sendrook_workspace::write_atomic(path, &bytes)?)
    }

    pub fn set_user_settings(&self, s: UserSettings) {
        *self.user.write().unwrap_or_else(PoisonError::into_inner) = s;
    }

    pub fn user_settings(&self) -> UserSettings {
        self.user
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
