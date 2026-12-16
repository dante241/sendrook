//! SOAP requests: the services, ports and operations of a request's WSDL, and the
//! sample envelope of an operation.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{Id, RequestKind, ResponseBody, SendContext, SoapServices};
use sendrook_soap::envelope;
use sendrook_soap::error::SoapError;
use sendrook_soap::wsdl::{Loader, Location, WSDL_MAX_BYTES, Wsdl};
use url::{Origin, Url};

use crate::console_redact::{self, Secrets};
use crate::drafts::current;
use crate::paths::{canonical_root, checked};
use crate::send::{ExecutionResult, Ran, ScopeScripts, SendScope};
use crate::vars::effective_env;
use crate::{CancellationToken, Engine, EngineError};

/// Request id, interpolated WSDL location and environment id of a loaded WSDL.
type SoapKey = (Id, String, Option<Id>);

/// A loaded WSDL and when its documents were fetched.
struct Loaded {
    wsdl: Wsdl,
    fetched_unix_ms: u64,
}

/// Loaded WSDLs of the open workspace.
#[derive(Default)]
pub(crate) struct SoapCache {
    entries: Mutex<HashMap<SoapKey, Arc<Loaded>>>,
}

impl SoapCache {
    /// Drops every WSDL (another workspace was opened).
    pub(crate) fn clear(&self) {
        self.lock().clear();
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<SoapKey, Arc<Loaded>>> {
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
        let loaded = self.soap_wsdl(id, ctx, refresh).await?;
        Ok(SoapServices {
            fetched_unix_ms: loaded.fetched_unix_ms,
            ..loaded.wsdl.services()
        })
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
        let loaded = self.soap_wsdl(id, ctx, false).await?;
        Ok(envelope::skeleton(&loaded.wsdl, service, port, operation)?)
    }

    /// The WSDL of request `id` (its `soap.wsdl` interpolated), from the cache unless
    /// `refresh`. URL documents are `GET`s sent like the request (proxy, TLS, a console
    /// entry each, no history, no scripts), with its auth only on the origin of the
    /// request URL or of the root WSDL; files must lie under the workspace root.
    async fn soap_wsdl(
        &self,
        id: Id,
        ctx: &SendContext,
        refresh: bool,
    ) -> Result<Arc<Loaded>, EngineError> {
        let files = self.send_files().await?;
        let env = {
            let s = self.session().await?;
            let kind = current(&s, id)?.request.kind;
            if kind != RequestKind::Soap {
                return Err(EngineError::SendKindUnsupported { kind });
            }
            effective_env(&s.workspace, ctx, &files)
        };
        let (resolved, fills) = self.preview_resolved(id, ctx, &files).await?;
        let location = (resolved.soap.as_ref()).map_or("", |s| s.wsdl.trim());
        if location.is_empty() {
            return Err(EngineError::SoapWsdlMissing);
        }
        let key = (id, location.to_owned(), env);
        if !refresh && let Some(loaded) = self.soap_wsdls.lock().get(&key) {
            return Ok(Arc::clone(loaded));
        }
        let root = match Url::parse(location) {
            Ok(url) if matches!(url.scheme(), "http" | "https") => Location::Url(url),
            _ => Location::File(location.to_owned()),
        };
        // Origins the request's auth may go to: the request URL's and the root WSDL's.
        let mut trusted: Vec<Origin> = Url::parse(&resolved.request.url)
            .map(|u| u.origin())
            .into_iter()
            .collect();
        if let Location::Url(url) = &root {
            trusted.push(url.origin());
        }
        let load = async {
            let mut loader = Loader::new(root);
            while let Some(at) = loader.pending().into_iter().next() {
                let bytes = match &at {
                    Location::Url(url) => {
                        let auth = trusted.contains(&url.origin());
                        Box::pin(self.soap_get(id, ctx, url, auth)).await?
                    }
                    Location::File(path) => self.soap_file(path.clone()).await?,
                };
                loader.add(&at, &bytes)?;
            }
            Ok::<_, EngineError>(loader.finish()?)
        };
        let wsdl = load.await.map_err(|e| hide_location(e, &fills))?;
        let loaded = Arc::new(Loaded {
            wsdl,
            fetched_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
        });
        self.soap_wsdls.lock().insert(key, Arc::clone(&loaded));
        Ok(loaded)
    }

    /// The body of a `GET` of `url` sent as request `id`, with its auth when `auth`.
    async fn soap_get(
        &self,
        id: Id,
        ctx: &SendContext,
        url: &Url,
        auth: bool,
    ) -> Result<Vec<u8>, EngineError> {
        let scope = SendScope {
            get: Some(url.to_string()),
            scripts: ScopeScripts::Skip,
            auth,
            ..SendScope::default()
        };
        let cancel = CancellationToken::new();
        let mut ran = Ran::default();
        let sent = self.run_scoped(id, ctx.clone(), cancel, None, &scope, &mut ran);
        let ExecutionResult::Completed { mut response, .. } = sent.await? else {
            return Err(EngineError::Http(sendrook_http::HttpError::Cancelled));
        };
        let (status, size) = (response.status, response.size.body);
        let body = match &mut response.body {
            _ if !(200..300).contains(&status) || size > WSDL_MAX_BYTES as u64 => None,
            ResponseBody::Memory(bytes) => Some(Ok(std::mem::take(bytes))),
            ResponseBody::File(path) => {
                let path = path.clone();
                Some(self.blocking(move || std::fs::read(path)).await?)
            }
        };
        self.discard(response).await;
        if !(200..300).contains(&status) {
            return Err(EngineError::SoapWsdlFetchFailed {
                location: url.to_string(),
                status,
            });
        }
        let Some(body) = body else {
            return Err(SoapError::WsdlTooLarge {
                bytes: size,
                max: WSDL_MAX_BYTES as u64,
            }
            .into());
        };
        body.map_err(|e| EngineError::Internal(e.to_string()))
    }

    /// The bytes of workspace file `path`, which must not leave the root unless the
    /// user allows it.
    async fn soap_file(&self, path: String) -> Result<Vec<u8>, EngineError> {
        let root = self.session().await?.root.clone();
        let allow = self.user_settings().allow_outside_workspace;
        let read = self.blocking(move || {
            let mut full = root.join(&path);
            if !allow {
                checked(&canonical_root(&root), &mut full)?;
            }
            std::fs::read(&full).map_err(|e| {
                EngineError::from(SoapError::WsdlInvalid {
                    location: path,
                    line: 0,
                    column: 0,
                    message: e.to_string(),
                })
            })
        });
        read.await?
    }
}

/// `e` naming its document like a console entry names a URL: without user info,
/// sensitive query values and the secret values of the send (`fills`).
fn hide_location(mut e: EngineError, fills: &[String]) -> EngineError {
    if let EngineError::SoapWsdlFetchFailed { location, .. }
    | EngineError::Soap(SoapError::WsdlInvalid { location, .. }) = &mut e
    {
        let mut secrets = Secrets::of(fills);
        let (shown, _) = console_redact::url(location, &mut secrets);
        *location = secrets.scrub(&shown).unwrap_or(shown);
    }
    e
}
