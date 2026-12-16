//! Mocks saved in user settings, per workspace, scoped like workspace trust to the
//! engine's workspace id and root (see [`sendrook_engine::settings::Scope`]).

use std::path::{Path, PathBuf};

use sendrook_engine::settings::{Scope, in_scope, is};
use sendrook_engine::{Engine, EngineError};
use sendrook_model::{Id, MOCK_DEFAULT_PORT, MockDef, MockInfo, MockKnobs, MockSource, SavedMock};

use crate::Mocks;

/// Whether saved mock `m` belongs to `scope`.
fn mock_in_scope(m: &SavedMock, scope: &Scope) -> bool {
    in_scope(m, scope)
}

/// Whether saved mock `m` is entry `id` of `scope`.
fn mock_is(m: &SavedMock, id: Id, scope: &Scope) -> bool {
    is(m, id, scope)
}

impl Mocks {
    /// Saved mocks of the open workspace.
    pub fn mock_servers(&self, engine: &Engine) -> Vec<SavedMock> {
        let Some(scope) = engine.saved_scope() else {
            return Vec::new();
        };
        let all = engine.user_settings().mock_servers;
        all.into_iter()
            .filter(|m| mock_in_scope(m, &scope))
            .collect()
    }

    /// Saves a mock of spec `spec_path`, or returns the one already saved for it: named
    /// after the spec's title (else its file name), on the lowest free port from 4010.
    pub async fn mock_server_create(
        &self,
        engine: &Engine,
        spec_path: &str,
    ) -> Result<SavedMock, EngineError> {
        let scope = engine.workspace_of().await?;
        let source = MockSource::Spec {
            path: spec_path.to_owned(),
        };
        let mine = |m: &SavedMock| mock_in_scope(m, &scope);
        if let Some(m) = (self.mock_servers(engine).into_iter()).find(|m| m.source == source) {
            return Ok(m);
        }
        let (root, path) = (PathBuf::from(&scope.1), spec_path.to_owned());
        let (text, _) = engine
            .blocking(move || sendrook_workspace::read_spec(&root, &path))
            .await??;
        let title = sendrook_spec::doc(&text)?.title;
        let name = match title.trim() {
            "" => Path::new(spec_path)
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
            title => title.to_owned(),
        } + " mock";
        let new = SavedMock {
            id: Id::new(),
            workspace_id: scope.0,
            root: scope.1.clone(),
            name,
            source,
            port: MOCK_DEFAULT_PORT,
            knobs: MockKnobs::default(),
            seed: None,
        };
        let mut stored = new.clone();
        engine.edit_settings(|s| {
            let existing = s
                .mock_servers
                .iter()
                .find(|m| mine(m) && m.source == new.source);
            if let Some(m) = existing {
                stored = m.clone();
                return Ok(());
            }
            let taken = |p: u16| s.mock_servers.iter().any(|m| mine(m) && m.port == p);
            // Port 0 (any free port) once every port from 4010 is taken.
            let port = (MOCK_DEFAULT_PORT..=u16::MAX).find(|p| !taken(*p));
            stored = SavedMock {
                port: port.unwrap_or(0),
                ..new.clone()
            };
            s.mock_servers.push(stored.clone());
            Ok(())
        })?;
        Ok(stored)
    }

    /// Stops saved mock `id` if it runs, then deletes it.
    pub async fn mock_server_delete(&self, engine: &Engine, id: Id) -> Result<(), EngineError> {
        let scope = engine.workspace_of().await?;
        let not_found = || EngineError::MockNotFound { id };
        let saved = engine.user_settings().mock_servers;
        if !saved.iter().any(|m| mock_is(m, id, &scope)) {
            return Err(not_found());
        }
        self.mock_stop(engine, id).await?;
        engine.edit_settings(|s| {
            let at = s.mock_servers.iter().position(|m| mock_is(m, id, &scope));
            s.mock_servers.remove(at.ok_or_else(not_found)?);
            Ok(())
        })
    }

    /// Starts saved mock `id` on its saved port with its saved knobs.
    pub async fn mock_start_saved(&self, engine: &Engine, id: Id) -> Result<MockInfo, EngineError> {
        let scope = engine.workspace_of().await?;
        let saved = engine.user_settings().mock_servers;
        let m = saved.into_iter().find(|m| mock_is(m, id, &scope));
        let m = m.ok_or(EngineError::MockNotFound { id })?;
        self.mock_start(
            engine,
            MockDef {
                id: m.id,
                name: m.name,
                source: m.source,
                port: m.port,
                knobs: m.knobs,
                seed: m.seed,
                collection: None,
            },
        )
        .await
    }
}

/// Writes `knobs` to saved mock `id`; `false` when no saved mock has that id.
pub(crate) fn save_mock_knobs(
    engine: &Engine,
    id: Id,
    knobs: MockKnobs,
) -> Result<bool, EngineError> {
    let Some(scope) = engine.saved_scope() else {
        return Ok(false);
    };
    let saved = engine.user_settings().mock_servers;
    if !saved.iter().any(|m| mock_is(m, id, &scope)) {
        return Ok(false);
    }
    let mut found = false;
    engine.edit_settings(|s| {
        let m = s.mock_servers.iter_mut().find(|m| mock_is(m, id, &scope));
        found = m.map(|m| m.knobs = knobs.clone()).is_some();
        Ok(())
    })?;
    Ok(found)
}
