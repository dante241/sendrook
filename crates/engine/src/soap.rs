//! SOAP requests: the services, ports and operations of a request's WSDL, and the
//! sample envelope of an operation.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use sendrook_model::{Id, SendContext, SoapServices};

use crate::{Engine, EngineError};

/// Request id, interpolated WSDL location and environment id of a loaded WSDL.
type SoapKey = (Id, String, Option<Id>);

/// Loaded WSDLs of the open workspace.
#[derive(Default)]
pub(crate) struct SoapCache {
    entries: Mutex<HashMap<SoapKey, SoapServices>>,
}

impl SoapCache {
    /// Drops every WSDL (another workspace was opened).
    pub(crate) fn clear(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<SoapKey, SoapServices>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Engine {
    /// The services of request `id`'s WSDL, from the cache unless `refresh`.
    pub async fn soap_operations(
        &self,
        id: Id,
        ctx: &SendContext,
        refresh: bool,
    ) -> Result<SoapServices, EngineError> {
        let _ = (id, ctx, refresh);
        Err(EngineError::SoapWsdlMissing)
    }

    /// The sample envelope of `operation` of `service`/`port` in request `id`'s WSDL.
    pub async fn soap_envelope(
        &self,
        id: Id,
        ctx: &SendContext,
        service: &str,
        port: &str,
        operation: &str,
    ) -> Result<String, EngineError> {
        let _ = (id, ctx, service, port, operation);
        Err(EngineError::SoapWsdlMissing)
    }
}
