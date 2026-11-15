//! Request body encoding: the one place body kinds turn into wire bytes.

use sendrook_model::ResolvedBody;

use crate::HttpError;

/// Encoded request body; `None` means the request has no body at all.
pub(crate) fn encode(body: &ResolvedBody) -> Result<Option<Vec<u8>>, HttpError> {
    match body {
        ResolvedBody::None => Ok(None),
        ResolvedBody::Raw { text, .. } => Ok(Some(text.as_bytes().to_vec())),
        ResolvedBody::FormUrlencoded(_) | ResolvedBody::Multipart(_) | ResolvedBody::Binary(_) => {
            Err(HttpError::Body(
                "form, multipart and binary bodies are not supported yet".into(),
            ))
        }
    }
}
