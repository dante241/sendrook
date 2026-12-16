//! What the UI does with recorded sends: list and search them, read one, show its
//! stored response, open it as an unsaved request, save it into the workspace, delete
//! and clear them.

use std::sync::{Arc, PoisonError};

use sendrook_model::cookie::parse_set_cookie;
use sendrook_model::{
    Body, Diagnostic, HistoryBody, HistoryClearScope, HistoryEntry, HistoryOpened, HistoryPage,
    HistoryQuery, Id, Item, McpTransport, PartValue, Request, RequestDraft, ResponseSource,
    ResponseView, SavedAs, Size,
};
use sendrook_storage::StoredBody;

use super::HistoryState;
use crate::console_redact::MASK;
use crate::drafts::{Unsaved, current};
use crate::examples::body_info;
use crate::leaks::{AUTH_KEYS, auth_secret_mut};
use crate::ops::items_mut;
use crate::response::ResponseSnapshot;
use crate::vars::container_ancestry;
use crate::{Engine, EngineError};

/// Bytes of a body searched for a preview line, as the search index keeps.
const SEARCHED_BYTES: usize = 64 * 1024;
/// Characters of a preview line.
const PREVIEW_CHARS: usize = 160;
/// Characters kept before the match when a preview line is cut.
const PREVIEW_LEAD: usize = 40;
/// Text this short only matches URLs and names: the preview stays the URL path.
const MIN_PREVIEW_CHARS: usize = 3;

impl Engine {
    /// The open history store, else why history is off.
    pub(crate) fn history(&self) -> Result<Arc<HistoryState>, EngineError> {
        if let Some(state) = self.shared.history_state() {
            return Ok(state);
        }
        let off = self
            .shared
            .history_off
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        Err(match off.as_ref() {
            Some(off) => off.error(),
            None => EngineError::HistoryUnavailable {
                reason: "no data folder".into(),
            },
        })
    }

    /// Entries of the open workspace, newest first, a page at a time; `text` of at
    /// least 3 characters also sets each entry's preview to the first matching header
    /// or body line.
    pub async fn history_list(&self, query: HistoryQuery) -> Result<HistoryPage, EngineError> {
        let state = self.history()?;
        let workspace = self.session().await?.workspace.id;
        self.blocking(move || {
            let mut page = state.store.list(workspace, &query)?;
            let text = query.text.as_deref().map(str::trim).unwrap_or_default();
            if text.chars().count() >= MIN_PREVIEW_CHARS {
                let needle = text.to_lowercase();
                for summary in &mut page.entries {
                    let Some(entry) = state.store.get(summary.id)? else {
                        continue;
                    };
                    let body = state.store.body_head(summary.id, SEARCHED_BYTES)?;
                    if let Some(line) = preview(&entry, body.as_ref(), &needle) {
                        summary.preview = line;
                    }
                }
            }
            Ok(page)
        })
        .await?
    }

    pub async fn history_get(&self, id: Id) -> Result<HistoryEntry, EngineError> {
        let state = self.history()?;
        self.blocking(move || state.store.get(id))
            .await??
            .ok_or(EngineError::HistoryNotFound { id })
    }

    /// Shows the stored response of entry `id` under viewer `view_id` (read with
    /// `response_text`, released with `close_response`); `None` for a failed send.
    pub async fn history_view(
        &self,
        view_id: &str,
        id: Id,
    ) -> Result<Option<ResponseView>, EngineError> {
        let (entry, body) = self.history_entry(id).await?;
        self.install_stored(view_id, &entry, body)
    }

    /// Opens entry `id` as a request that exists only in this session, attached to the
    /// collection or folder holding the original request (none once it is deleted), with
    /// its stored response under viewer `view_id`.
    pub async fn history_open(&self, view_id: &str, id: Id) -> Result<HistoryOpened, EngineError> {
        let (entry, body) = self.history_entry(id).await?;
        let mut request = entry.request.clone();
        request.id = Id::new();
        request.name.clone_from(&entry.summary.request_name);
        let warnings = masked_fields(&request);
        let parent_id = {
            let mut s = self.session().await?;
            let parent = crate::vars::parent_of(&s, entry.request.id);
            s.drafts.1.insert(
                request.id,
                Unsaved {
                    request: request.clone(),
                    parent,
                },
            );
            parent
        };
        let view = self.install_stored(view_id, &entry, body)?;
        Ok(HistoryOpened {
            draft: RequestDraft {
                request,
                dirty: false,
                conflict: None,
            },
            parent_id,
            view,
            warnings,
        })
    }

    /// Saves the request of entry `id` as a new request (new id) named `name` (else
    /// the recorded name) under the collection or folder `parent`.
    pub async fn history_save(
        &self,
        id: Id,
        parent: Id,
        name: Option<String>,
    ) -> Result<SavedAs, EngineError> {
        let (entry, _) = self.history_entry(id).await?;
        let mut request = entry.request;
        request.id = Id::new();
        request.name = name.unwrap_or(entry.summary.request_name);
        let mut s = self.session().await?;
        self.save_under(&mut s, parent, request).await
    }

    /// Saves the unsaved request `id` (opened from history) under the collection or
    /// folder `parent`, keeping its id, named `name` (else its own name).
    pub async fn request_save_as(
        &self,
        id: Id,
        parent: Id,
        name: Option<String>,
    ) -> Result<SavedAs, EngineError> {
        self.history()?;
        let mut s = self.session().await?;
        if !s.drafts.1.contains_key(&id) {
            return Err(EngineError::NotFound(id));
        }
        let mut request = current(&s, id)?.request;
        if let Some(name) = name {
            request.name = name;
        }
        let saved = self.save_under(&mut s, parent, request).await?;
        s.drafts.0.remove(&id);
        s.drafts.1.remove(&id);
        Ok(saved)
    }

    /// Deletes entries `ids`; returns how many there were.
    pub async fn history_delete(&self, ids: Vec<Id>) -> Result<u64, EngineError> {
        let state = self.history()?;
        let workspace = self.session().await?.workspace.id;
        self.blocking(move || {
            let n = state.store.delete(&ids)?;
            if n > 0 {
                state.changed(Some(workspace));
            }
            Ok(n)
        })
        .await?
    }

    /// Deletes the entries of the open workspace, or of every workspace.
    pub async fn history_clear(&self, scope: HistoryClearScope) -> Result<u64, EngineError> {
        let state = self.history()?;
        let workspace = match scope {
            HistoryClearScope::Workspace => Some(self.session().await?.workspace.id),
            HistoryClearScope::All => None,
        };
        self.blocking(move || {
            let n = state.store.clear(workspace)?;
            if n > 0 {
                state.changed(workspace);
            }
            Ok(n)
        })
        .await?
    }

    /// Entry `id` and its stored response body.
    async fn history_entry(
        &self,
        id: Id,
    ) -> Result<(HistoryEntry, Option<StoredBody>), EngineError> {
        self.stored_entry(id)
            .await?
            .ok_or(EngineError::HistoryNotFound { id })
    }

    /// Entry `id` (if still stored) and its stored response body.
    pub(crate) async fn stored_entry(
        &self,
        id: Id,
    ) -> Result<Option<(HistoryEntry, Option<StoredBody>)>, EngineError> {
        let state = self.history()?;
        self.blocking(move || {
            let Some(entry) = state.store.get(id)? else {
                return Ok(None);
            };
            let body = state.store.body(id)?;
            Ok(Some((entry, body)))
        })
        .await?
    }

    /// The stored response of `entry` as a snapshot; `None` for a failed send.
    pub(crate) fn stored_snapshot(
        entry: &HistoryEntry,
        body: Option<StoredBody>,
    ) -> Result<Option<(ResponseSnapshot, bool)>, EngineError> {
        let Some(r) = &entry.response else {
            return Ok(None);
        };
        let (bytes, truncated) = body.map_or((Vec::new(), false), |b| (b.bytes, b.truncated));
        let snapshot = ResponseSnapshot::in_memory(
            entry.summary.request_id,
            r.status,
            r.reason.clone(),
            r.version,
            r.headers.clone(),
            bytes,
        )
        .map_err(|e| EngineError::HistoryIo(e.to_string()))?;
        Ok(Some((snapshot, truncated || entry.summary.truncated)))
    }

    /// Puts the stored response of `entry` under viewer `view_id`.
    fn install_stored(
        &self,
        view_id: &str,
        entry: &HistoryEntry,
        body: Option<StoredBody>,
    ) -> Result<Option<ResponseView>, EngineError> {
        let Some((snapshot, truncated)) = Self::stored_snapshot(entry, body)? else {
            return Ok(None);
        };
        let Some(r) = &entry.response else {
            return Ok(None);
        };
        let snapshot = Arc::new(snapshot);
        let view = ResponseView {
            snapshot_id: snapshot.id,
            previous_snapshot_id: None,
            history_id: Some(entry.summary.id),
            source: ResponseSource::History {
                history_id: entry.summary.id,
                truncated,
            },
            status: r.status,
            reason: r.reason.clone(),
            version: r.version,
            url: entry.summary.url.clone(),
            cookies: (r.headers.iter())
                .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
                .filter_map(|(_, v)| parse_set_cookie(v))
                .collect(),
            headers: r.headers.clone(),
            size: Size {
                body: snapshot.len(),
                ..r.size.clone()
            },
            timing: r.timing.clone(),
            redirects: vec![],
            tls: None,
            sent: entry.sent.clone(),
            encoding: None,
            body: body_info(&snapshot),
            warnings: vec![],
            script_logs: entry.script_logs.clone(),
            tests: entry.tests.clone(),
        };
        self.responses.install(view_id, snapshot, view.clone());
        Ok(Some(view))
    }

    /// Writes `request` as a new request file under the collection or folder `parent`
    /// (`history.parent_missing` when there is none, nothing written).
    async fn save_under(
        &self,
        s: &mut crate::Session,
        parent: Id,
        request: Request,
    ) -> Result<SavedAs, EngineError> {
        if container_ancestry(&s.workspace, parent).is_none() {
            return Err(EngineError::HistoryParentMissing { id: parent });
        }
        let warnings = masked_fields(&request);
        let id = request.id;
        self.commit(s, |ws| {
            items_mut(ws, parent)
                .ok_or(EngineError::HistoryParentMissing { id: parent })?
                .push(Item::Request(request));
            Ok(())
        })
        .await?;
        Ok(SavedAs {
            request_id: id,
            warnings,
        })
    }
}

/// `history.masked_fields` naming every place of `request` holding a masked value
/// (`headers.<Name>`, `params.<name>`, `auth.<key>`, `body`, `messages.<name>`,
/// `grpc.message`, `mcp.arguments`, `mcp.env.<KEY>`); none when nothing is.
fn masked_fields(request: &Request) -> Vec<Diagnostic> {
    let mut fields: Vec<String> = Vec::new();
    let masked = |v: &str| v.contains(MASK);
    for h in request.headers.iter().filter(|h| masked(&h.value)) {
        fields.push(format!("headers.{}", h.key));
    }
    for p in request.params.iter().filter(|p| masked(&p.value)) {
        fields.push(format!("params.{}", p.key));
    }
    let mut auth = request.auth.clone();
    for key in AUTH_KEYS {
        if auth_secret_mut(&mut auth, key).is_some_and(|v| masked(v)) {
            fields.push(format!("auth.{key}"));
        }
    }
    let body = match &request.body {
        Body::Raw { text, .. } => masked(text),
        Body::FormUrlencoded { fields, .. } => fields.iter().any(|f| masked(&f.value)),
        Body::Multipart { parts, .. } => parts
            .iter()
            .any(|p| matches!(&p.value, PartValue::Text { value, .. } if masked(value))),
        Body::Graphql {
            query, variables, ..
        } => masked(query) || masked(variables),
        Body::None | Body::Binary { .. } => false,
    };
    if body {
        fields.push("body".into());
    }
    for m in request.realtime.iter().flat_map(|r| &r.messages) {
        if masked(&m.text) {
            fields.push(format!("messages.{}", m.name));
        }
    }
    if request.grpc.as_ref().is_some_and(|g| masked(&g.message)) {
        fields.push("grpc.message".into());
    }
    if let Some(mcp) = &request.mcp {
        if mcp.call.as_ref().is_some_and(|c| masked(&c.arguments)) {
            fields.push("mcp.arguments".into());
        }
        if let McpTransport::Stdio { env, .. } = &mcp.transport {
            for row in env.iter().filter(|row| masked(&row.value)) {
                fields.push(format!("mcp.env.{}", row.key));
            }
        }
    }
    if fields.is_empty() {
        return vec![];
    }
    let list = fields.join(", ");
    vec![
        Diagnostic::new(
            "history.masked_fields",
            format!("masked values were kept as {MASK}: {list}"),
        )
        .arg("fields", list),
    ]
}

/// The first header line (sent, then received) or line of the request then response
/// body (their first 64 KiB) containing `needle` (lowercase), cut to 160 characters.
fn preview(entry: &HistoryEntry, body: Option<&StoredBody>, needle: &str) -> Option<String> {
    let sent = (entry.sent.iter())
        .flat_map(|s| s.headers.iter())
        .map(|h| format!("{}: {}", h.name, h.value));
    let received = (entry.response.iter())
        .flat_map(|r| r.headers.iter())
        .map(|(n, v)| format!("{n}: {v}"));
    if let Some(line) = sent
        .chain(received)
        .find(|l| l.to_lowercase().contains(needle))
    {
        return Some(cut(&line, needle));
    }
    let request_body = match &entry.request_body {
        HistoryBody::Text { text, .. } => text.as_bytes(),
        _ => &[],
    };
    let response_body = body.map_or(&[][..], |b| b.bytes.as_slice());
    [request_body, response_body].into_iter().find_map(|bytes| {
        let text = String::from_utf8_lossy(&bytes[..bytes.len().min(SEARCHED_BYTES)]);
        text.lines()
            .find(|l| l.to_lowercase().contains(needle))
            .map(|l| cut(l, needle))
    })
}

/// `line` trimmed, at most [`PREVIEW_CHARS`] characters, starting shortly before the
/// match when the match lies further in.
fn cut(line: &str, needle: &str) -> String {
    let line = line.trim();
    let lower = line.to_lowercase();
    let at = lower.find(needle).map_or(0, |b| lower[..b].chars().count());
    let skip = match line.chars().count() > PREVIEW_CHARS {
        true => at.saturating_sub(PREVIEW_LEAD),
        false => 0,
    };
    line.chars().skip(skip).take(PREVIEW_CHARS).collect()
}
