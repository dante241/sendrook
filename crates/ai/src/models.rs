//! Model lists of a provider and the connection test.

use std::time::Duration;

use sendrook_http::{HttpError, SendOptions, send_streaming};
use sendrook_model::{AiConnection, AiModels, AiProvider, ResolvedRequest, UserSettings};

use sendrook_engine::{CancellationToken, Engine, EngineError};

use crate::{
    AI_ERROR_BODY_LIMIT, AiLimits, AiService, ai_api_key, ai_request, ai_transport, check_endpoint,
    check_model, secs, wire,
};

/// Bytes of a model list body read; a longer list is not parsed.
const MODELS_BODY_LIMIT: usize = 1_048_576;

/// The status, `retry-after` and the body read of one answer.
struct Answer {
    status: u16,
    retry_after: Option<String>,
    body: Vec<u8>,
}

impl Answer {
    fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

impl AiService {
    /// Models listed by `provider` next to the configured ones; a failed listing is a
    /// warning (`ai.models_unavailable`), never an error. Settings are not written.
    pub async fn ai_models(
        &self,
        engine: &Engine,
        provider: AiProvider,
    ) -> Result<AiModels, EngineError> {
        let user = engine.user_settings();
        let configured = user.ai.models(provider).to_vec();
        let (discovered, warnings) = match self.list_models(engine, provider, &user).await {
            Ok(discovered) => (discovered, vec![]),
            Err(e) => {
                let warning = EngineError::AiModelsUnavailable {
                    provider: provider.as_str().to_owned(),
                    cause: e.code().to_owned(),
                };
                (vec![], vec![warning.diagnostic()])
            }
        };
        Ok(AiModels {
            discovered,
            configured,
            warnings,
        })
    }

    /// One minimal chat request to `provider` with its default model, no workspace data.
    pub async fn ai_test_connection(
        &self,
        engine: &Engine,
        provider: AiProvider,
    ) -> Result<AiConnection, EngineError> {
        let user = engine.user_settings();
        let model = check_model(&user.ai, provider)?;
        let endpoint = check_endpoint(&user.ai, provider)?;
        let key = ai_api_key(engine, provider).await?;
        let limits = self.limits;
        let headers = wire::headers(
            provider,
            key.as_deref(),
            user.ai.gateway.auth_scheme,
            &user.ai.gateway.custom_headers,
        );
        let body = wire::body(provider, &model, "", "ping", 1);
        let request = ai_request("POST", &endpoint, headers, Some(body), limits.head_ms);
        let opts = ai_transport(engine, &user, &endpoint).await?;
        let answer = call(&request, &opts, limits, AI_ERROR_BODY_LIMIT, false).await?;
        if !answer.is_success() {
            return Err(wire::status_error(
                provider,
                answer.status,
                answer.retry_after.as_deref(),
                &answer.body,
                &model,
                key.as_deref(),
            ));
        }
        Ok(AiConnection {
            model,
            status: answer.status,
        })
    }

    /// The model names `provider` lists under the same checks and network rules as a
    /// send; any failure is the error it raised.
    async fn list_models(
        &self,
        engine: &Engine,
        provider: AiProvider,
        user: &UserSettings,
    ) -> Result<Vec<String>, EngineError> {
        check_endpoint(&user.ai, provider)?;
        let url = wire::models_endpoint(provider, user.ai.base_url(provider));
        let key = ai_api_key(engine, provider).await?;
        let limits = self.limits;
        // The chat headers without a body: no `content-type`, a JSON `accept`.
        let headers = wire::headers(
            provider,
            key.as_deref(),
            user.ai.gateway.auth_scheme,
            &user.ai.gateway.custom_headers,
        )
        .into_iter()
        .filter(|(name, _)| name != "content-type")
        .map(|(name, value)| match name.as_str() {
            "accept" => (name, "application/json".to_owned()),
            _ => (name, value),
        })
        .collect();
        let request = ai_request("GET", &url, headers, None, limits.head_ms);
        let opts = ai_transport(engine, user, &url).await?;
        let answer = call(&request, &opts, limits, MODELS_BODY_LIMIT, true).await?;
        if !answer.is_success() {
            return Err(wire::status_error(
                provider,
                answer.status,
                answer.retry_after.as_deref(),
                &answer.body,
                "",
                key.as_deref(),
            ));
        }
        wire::parse_models(provider, &answer.body).ok_or_else(|| EngineError::AiProviderError {
            status: answer.status.to_string(),
            message: "the answer is not a model list".into(),
        })
    }
}

/// Sends `request` and reads at most `limit` body bytes, the body of a 2xx answer only
/// when `read_success`; the whole call is bounded by the total limit. The connection
/// is closed when this returns.
async fn call(
    request: &ResolvedRequest,
    opts: &SendOptions,
    limits: AiLimits,
    limit: usize,
    read_success: bool,
) -> Result<Answer, EngineError> {
    let deadline = tokio::time::Instant::now() + Duration::from_millis(limits.total_ms);
    let total = || EngineError::AiTimeout {
        phase: "total".into(),
        secs: secs(limits.total_ms),
    };
    let unreachable = |e: HttpError| EngineError::AiUnreachable {
        endpoint: request.url.clone(),
        cause: e.code().to_owned(),
    };
    let conn = CancellationToken::new();
    let _close = conn.clone().drop_guard();
    let streamed =
        match tokio::time::timeout_at(deadline, send_streaming(request, opts, conn)).await {
            Err(_) => return Err(total()),
            Ok(Err(HttpError::Timeout(_))) => {
                return Err(EngineError::AiTimeout {
                    phase: "head".into(),
                    secs: secs(limits.head_ms),
                });
            }
            Ok(Err(e)) => return Err(unreachable(e)),
            Ok(Ok(streamed)) => streamed,
        };
    let mut answer = Answer {
        status: streamed.head.status,
        retry_after: (streamed.head.headers.iter())
            .find(|(name, _)| name.eq_ignore_ascii_case("retry-after"))
            .map(|(_, value)| value.clone()),
        body: Vec::new(),
    };
    if answer.is_success() && !read_success {
        return Ok(answer);
    }
    let mut chunks = streamed.chunks;
    while answer.body.len() < limit {
        match tokio::time::timeout_at(deadline, chunks.recv()).await {
            Err(_) => return Err(total()),
            Ok(None) => break,
            Ok(Some(Ok(bytes))) => answer.body.extend_from_slice(&bytes),
            Ok(Some(Err(e))) => return Err(unreachable(e)),
        }
    }
    answer.body.truncate(limit);
    Ok(answer)
}
