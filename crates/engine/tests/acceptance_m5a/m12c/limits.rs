//! Agent limits: no tools, models refusing tools, the round cap, the per-reply call
//! cap, argument and result sizes, conversation size, and the reply timeouts counted
//! per round only.

use sendrook_ai::AiLimits;
use sendrook_model::{AiAsk, AiEvent, AiProvider, AiToolOutcome};
use sendrook_test_support::ai::{FakeReply, Stall};
use serde_json::json;

use super::support::{
    Fx, MAIN, QUESTION, Step, a0, args, awaiting, code, conv, done, ending, fail, failed, fx,
    fx_with, json, must, q, q_in, req_args, results, scripted, text, tool_contents,
    tool_result_blocks, tools,
};

/// `{"workspace":"aaa…"}` of exactly `len` bytes.
fn args_of_len(len: usize) -> String {
    format!(r#"{{"workspace":"{}"}}"#, "a".repeat(len - 16))
}

// ---------------------------------------------------------------- tools

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_service_without_tools_refuses_agent_mode_only() {
    let fx = fx(AiProvider::Anthropic, |_| vec![]).await;
    let a0 = a0();
    let r = a0
        .ai_prepare_from(fx.engine(), q(), Some(MAIN.into()))
        .await;
    assert_eq!(code(r), "ai.tools_unavailable");
    let r = (a0)
        .ai_continue(fx.engine(), Some(MAIN), "0123456789abcdef0123456789abcdef")
        .await;
    assert_eq!(code(r), "ai.tools_unavailable");
    let plain = AiAsk {
        agent: false,
        ..q()
    };
    let p = must(
        a0.ai_prepare_from(fx.engine(), plain, Some(MAIN.into()))
            .await,
    );
    assert_eq!(p.conversation_id, None);
    assert_eq!(p.round, 0);
}

/// A fixture on `provider` whose F answers 400 with `error_body`.
async fn rejecting(provider: AiProvider, error_body: &str) -> Fx {
    let body = error_body.to_owned();
    fx_with(provider, AiLimits::default(), move |_| {
        let mut s = scripted(provider, vec![]);
        s.status = 400;
        s.error_body = Some(body);
        s
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_a_400_about_tools_is_tools_unsupported() {
    for (provider, body) in [
        (
            AiProvider::Ollama,
            r#"{"error":"registry.ollama.ai/library/m1 does not support tools"}"#,
        ),
        (
            AiProvider::OpenAi,
            r#"{"error":{"message":"Tools are not enabled"}}"#,
        ),
    ] {
        let fx = rejecting(provider, body).await;
        let p = fx.ask().await;
        let (c, detail) = failed(&fx.send(&p).await);
        assert_eq!(c, "ai.tools_unsupported", "{provider:?}");
        assert_eq!(
            detail.get("model").map(String::as_str),
            Some("m1"),
            "{provider:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_other_400s_stay_provider_errors() {
    let fx = rejecting(AiProvider::OpenAi, r#"{"error":{"message":"bad request"}}"#).await;
    let p = fx.ask().await;
    let (c, detail) = failed(&fx.send(&p).await);
    assert_eq!(c, "ai.provider_error");
    assert_eq!(detail.get("status").map(String::as_str), Some("400"));

    let fx = rejecting(
        AiProvider::OpenAi,
        r#"{"error":{"message":"Tools are not enabled"}}"#,
    )
    .await;
    let plain = AiAsk {
        agent: false,
        ..q()
    };
    let p = must(fx.prepare(plain).await);
    let (c, _) = failed(&fx.send(&p).await);
    assert_eq!(c, "ai.provider_error");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_tools_unsupported_on_the_first_round_keeps_nothing() {
    let fx = rejecting(
        AiProvider::Ollama,
        r#"{"error":"registry.ollama.ai/library/m1 does not support tools"}"#,
    )
    .await;
    let p1 = fx.ask().await;
    let id = conv(&p1);
    failed(&fx.send(&p1).await);
    assert_eq!(code(fx.cont(&id).await), "ai.conversation_missing");
    let again = must(fx.prepare(q_in(&id, QUESTION)).await);
    assert_eq!(again.body_text, p1.body_text);
}

// ---------------------------------------------------------------- round cap

/// F asks `list_workspaces` nine times; the rounds of sending P1 and continuing.
async fn nine_calls() -> (Fx, Vec<super::support::Round>) {
    let fx = fx(AiProvider::Anthropic, |_| {
        (1..=9)
            .map(|i| tools("", &[(&format!("c{i}"), "list_workspaces", "{}")]))
            .collect()
    })
    .await;
    let p1 = fx.ask().await;
    let rounds = fx.drive(p1).await;
    (fx, rounds)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_eighth_round_with_calls_fails_round_limit() {
    let (_fx, rounds) = nine_calls().await;
    assert_eq!(rounds.len(), 8);
    for r in &rounds[..7] {
        awaiting(&r.events);
    }
    let (c, detail) = failed(&rounds[7].events);
    assert_eq!(c, "ai.agent_round_limit");
    assert_eq!(detail, args(&[("max", "8")]));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_round_limit_runs_no_eighth_call_and_blocks_continue() {
    let (fx, rounds) = nine_calls().await;
    let id = conv(&rounds[0].preview);
    assert_eq!(fx.f.requests().len(), 8);
    assert_eq!(fx.t.calls(), 7);
    assert_eq!(code(fx.cont(&id).await), "ai.agent_round_limit");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_new_question_after_the_limit_resends_the_limit_result() {
    let (fx, rounds) = nine_calls().await;
    let id = conv(&rounds[0].preview);
    let p = must(fx.prepare(q_in(&id, "go on")).await);
    assert_eq!(p.round, 1);
    let events = fx.send(&p).await;
    assert!(
        !matches!(ending(&events), AiEvent::Failed { .. }),
        "{events:?}"
    );
    let body = json(&p.body_text);
    let blocks = tool_result_blocks(&body, "c8");
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    assert_eq!(
        json(blocks[0]["content"].as_str().unwrap()),
        json!({"code": "ai.agent_round_limit", "max": 8})
    );
    assert_eq!(blocks[0]["is_error"], true);
}

// ---------------------------------------------------------------- calls and sizes

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_fifth_call_of_a_reply_is_skipped() {
    let fx = fx(AiProvider::Anthropic, |_| {
        let calls: Vec<(String, &str, &str)> = (1..=5)
            .map(|i| (format!("c{i}"), "list_workspaces", "{}"))
            .collect();
        let calls: Vec<(&str, &str, &str)> =
            calls.iter().map(|(i, n, a)| (i.as_str(), *n, *a)).collect();
        vec![tools("", &calls)]
    })
    .await;
    let p = fx.ask().await;
    let events = fx.send(&p).await;
    assert_eq!(fx.t.calls(), 4);
    let res = results(&events);
    assert_eq!(res.len(), 5, "{events:?}");
    assert_eq!(res[4].outcome, AiToolOutcome::Error);
    assert_eq!(res[4].code.as_deref(), Some("ai.tool_calls_limit"));
    assert_eq!(
        res[4].detail,
        "{\"code\":\"ai.tool_calls_limit\",\"max\":4}"
    );
    let next = awaiting(&events);
    assert_eq!(tool_contents(fx.provider, &json(&next.body_text)).len(), 5);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_oversized_args_fail_and_keep_nothing() {
    let big = args_of_len(65_537);
    let fx = fx(AiProvider::Anthropic, |_| {
        vec![tools("", &[("c1", "list_collections", &big)])]
    })
    .await;
    let p1 = fx.ask().await;
    let id = conv(&p1);
    let (c, detail) = failed(&fx.send(&p1).await);
    assert_eq!(c, "ai.tool_args_too_long");
    assert_eq!(detail, args(&[("limit", "65536")]));
    assert_eq!(fx.t.calls(), 0);
    assert_eq!(code(fx.cont(&id).await), "ai.conversation_missing");
    let again = must(fx.prepare(q_in(&id, QUESTION)).await);
    assert_eq!(again.body_text, p1.body_text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_args_at_the_limit_run() {
    let exact = args_of_len(65_536);
    assert_eq!(exact.len(), 65_536);
    let fx = fx(AiProvider::Anthropic, |_| {
        vec![tools("", &[("c1", "list_collections", &exact)])]
    })
    .await;
    let p = fx.ask().await;
    awaiting(&fx.send(&p).await);
    assert_eq!(fx.t.calls(), 1);
    assert_eq!(fx.t.seen()[0].args, json(&exact));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_long_results_are_cut() {
    let fx = fx(AiProvider::Anthropic, |w| {
        vec![tools("", &[("c1", "get_request", &req_args(w, "r1"))])]
    })
    .await;
    let structured = json!({"text": "a".repeat(40_000)});
    fx.t.script("get_request", Step::Ok(structured.clone()));
    let p = fx.ask().await;
    let events = fx.send(&p).await;
    let full = serde_json::to_string(&structured).unwrap();
    let want = format!("{}\n[truncated]", &full[..32_768]);
    let res = &results(&events)[0];
    assert_eq!(res.detail, want);
    let next = awaiting(&events);
    assert_eq!(tool_contents(fx.provider, &json(&next.body_text)), [want]);
}

// ---------------------------------------------------------------- conversation size

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_oversized_question_is_refused_and_creates_nothing() {
    let fx = fx(AiProvider::Anthropic, |_| vec![text(&["ok"])]).await;
    let p1 = fx.ask().await;
    let id = conv(&p1);
    done(&fx.send(&p1).await);
    let long = "q".repeat(600_000);
    let (c, detail) = fail(fx.prepare(q_in(&id, &long)).await);
    assert_eq!(c, "ai.conversation_too_long");
    assert_eq!(detail, args(&[("limit", "524288")]));
    assert_eq!(fx.f.requests().len(), 1);
    let fresh = AiAsk {
        question: long.clone(),
        ..q()
    };
    assert_eq!(code(fx.prepare(fresh).await), "ai.conversation_too_long");
    for _ in 0..3 {
        fx.ask().await;
    }
    must(fx.prepare(q_in(&id, "still here?")).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_refused_question_is_not_kept() {
    let fx = fx(AiProvider::Anthropic, |_| vec![text(&["ok"])]).await;
    let p1 = fx.ask().await;
    let id = conv(&p1);
    done(&fx.send(&p1).await);
    let long = "q".repeat(600_000);
    fail(fx.prepare(q_in(&id, &long)).await);
    let p = must(fx.prepare(q_in(&id, "short one")).await);
    assert!(!p.body_text.contains(&"q".repeat(1000)));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_growing_conversation_fails_when_the_next_body_is_too_long() {
    let fx = fx(AiProvider::Anthropic, |w| {
        (0..5)
            .map(|r| {
                let ids: Vec<String> = (0..4).map(|i| format!("g{r}{i}")).collect();
                let a = req_args(w, "r1");
                let calls: Vec<(&str, &str, &str)> = ids
                    .iter()
                    .map(|id| (id.as_str(), "get_request", a.as_str()))
                    .collect();
                tools("", &calls)
            })
            .collect()
    })
    .await;
    for _ in 0..20 {
        fx.t.script("get_request", Step::Ok(json!({"text": "a".repeat(40_000)})));
    }
    let p1 = fx.ask().await;
    let id = conv(&p1);
    let rounds = fx.drive(p1).await;
    assert_eq!(rounds.len(), 4);
    for r in &rounds[..3] {
        awaiting(&r.events);
    }
    let (c, detail) = failed(&rounds[3].events);
    assert_eq!(c, "ai.conversation_too_long");
    assert_eq!(detail, args(&[("limit", "524288")]));
    assert_eq!(fx.f.requests().len(), 4);
    assert_eq!(code(fx.cont(&id).await), "ai.conversation_too_long");
}

// ---------------------------------------------------------------- timeouts

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_tool_time_is_not_reply_time() {
    let limits = AiLimits {
        total_ms: 400,
        ..AiLimits::default()
    };
    let fx = fx_with(AiProvider::Anthropic, limits, |w| {
        scripted(
            AiProvider::Anthropic,
            vec![tools("", &[("c1", "send_request", &req_args(w, "r1"))])],
        )
    })
    .await;
    fx.t.script("send_request", Step::Sleep(800, json!({"status": 200})));
    let p = fx.ask().await;
    awaiting(&fx.send(&p).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_total_timeout_restarts_each_round() {
    let limits = AiLimits {
        total_ms: 1000,
        ..AiLimits::default()
    };
    let fx = fx_with(AiProvider::Anthropic, limits, |_| {
        let mut s = scripted(
            AiProvider::Anthropic,
            vec![tools("", &[("c1", "list_workspaces", "{}")]), text(&["ok"])],
        );
        s.stall = Stall::BeforeHead(600);
        s
    })
    .await;
    let p = fx.ask().await;
    let rounds = fx.drive(p).await;
    assert_eq!(rounds.len(), 2);
    awaiting(&rounds[0].events);
    done(&rounds[1].events);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_slow_reply_still_times_out() {
    let limits = AiLimits {
        total_ms: 400,
        ..AiLimits::default()
    };
    let fx = fx_with(AiProvider::Anthropic, limits, |_| {
        let mut s = scripted(
            AiProvider::Anthropic,
            vec![FakeReply::Text(
                ["a", "b", "c", "d", "e"]
                    .iter()
                    .map(|s| (*s).to_owned())
                    .collect(),
            )],
        );
        s.stall = Stall::Drip(150);
        s
    })
    .await;
    let p = fx.ask().await;
    let (c, detail) = failed(&fx.send(&p).await);
    assert_eq!(c, "ai.timeout");
    assert_eq!(detail.get("phase").map(String::as_str), Some("total"));
}
