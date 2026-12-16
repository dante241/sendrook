//! Scope checks of saved mocks kept in user settings, scoped like workspace trust to the
//! engine's workspace id and root (see [`crate::settings::Scope`]).

use sendrook_model::{Id, SavedMock};

use crate::settings::{Scope, in_scope, is};

/// Whether saved mock `m` belongs to `scope`.
pub(crate) fn mock_in_scope(m: &SavedMock, scope: &Scope) -> bool {
    in_scope(m, scope)
}

/// Whether saved mock `m` is entry `id` of `scope`.
pub(crate) fn mock_is(m: &SavedMock, id: Id, scope: &Scope) -> bool {
    is(m, id, scope)
}
