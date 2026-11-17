//! Environments, globals and collection/folder configuration.

use sendrook_model::{Environment, EnvironmentSnapshot, Id, ItemConfig, KeyValue, Variable};
use tokio::runtime::Handle;

use crate::vars::not_implemented;
use crate::{Engine, EngineError};

impl Engine {
    pub async fn environments(&self) -> Result<EnvironmentSnapshot, EngineError> {
        Err(not_implemented())
    }

    /// Sets the workspace's `active_env`; `None` clears it.
    pub async fn select_environment(
        &self,
        _id: Option<Id>,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        Err(not_implemented())
    }

    pub async fn create_environment(
        &self,
        _name: String,
        _expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        Err(not_implemented())
    }

    pub async fn save_environment(
        &self,
        _env: Environment,
        _expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        Err(not_implemented())
    }

    pub async fn delete_environment(
        &self,
        _id: Id,
        _expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        Err(not_implemented())
    }

    pub async fn set_globals(
        &self,
        _variables: Vec<Variable>,
        _expected_revision: u64,
    ) -> Result<EnvironmentSnapshot, EngineError> {
        Err(not_implemented())
    }

    /// Variables and headers of a collection or folder.
    pub async fn item_config(&self, _id: Id) -> Result<ItemConfig, EngineError> {
        Err(not_implemented())
    }

    pub async fn set_item_config(
        &self,
        _id: Id,
        _variables: Vec<Variable>,
        _headers: Vec<KeyValue>,
        _expected_revision: u64,
    ) -> Result<ItemConfig, EngineError> {
        Err(not_implemented())
    }

    /// The id of the environment named (case-insensitively) or identified by `name_or_id`.
    pub async fn find_environment(&self, _name_or_id: &str) -> Result<Id, EngineError> {
        Err(not_implemented())
    }

    /// Sync wrapper over [`Engine::find_environment`]; refuses to run inside an async runtime.
    pub fn find_environment_blocking(&self, name_or_id: &str) -> Result<Id, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.find_environment(name_or_id))
    }
}
