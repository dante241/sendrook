//! Rounds over each provider wire, and a waiting conversation across a provider
//! switch or a one-shot question.

use sendrook_model::{AiAsk, AiEvent, AiProvider};
use sendrook_test_support::ai::{FakeFormat, FakeProvider, FakeReply, FakeScript};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::super::support::{code, prepare, send};
use super::{QUESTION, calls, deltas, demo, drive, next_of, rig, run, tools, ws, ws_r1};
use crate::ai_support::ANT_KEY;

fn ends_done(events: &[AiEvent]) -> bool {
    matches!(events.last(), Some(AiEvent::Done { .. }))
}

/// No send of `rounds` got the fake's 400: every recorded request ended in a
/// round that did not fail, and nothing it streamed names `invalid tool history`.
fn assert_no_400(rounds: &[super::Round], requests: usize) {
    assert_eq!(requests, rounds.len(), "one answered request per send");
    for r in rounds {
        let shown = format!("{:?}", r.events);
        assert!(!shown.contains("invalid tool history"), "{shown}");
        assert!(!shown.contains("ai.tools_unsupported"), "{shown}");
        let failed = (r.events.iter()).find(|e| matches!(e, AiEvent::Failed { .. }));
        assert!(failed.is_none(), "{failed:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_anthropic_call_reaches_the_tool_with_its_args() {
    let reply = tools("Looking.", &[("toolu_1", "get_request", &ws_r1())]);
    let (fx, t) = rig(AiProvider::Anthropic, vec![reply]).await;
    let rounds = run(&fx, QUESTION).await;
    assert_eq!(deltas(&rounds[0].events), "Looking.");
    let seen = t.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].name, "get_request");
    assert_eq!(seen[0].args, json!({"workspace": "/w", "request_id": "r1"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_empty_args_reach_the_tool_as_an_empty_object() {
    let reply = tools("", &[("toolu_1", "list_workspaces", "")]);
    let raw = raw_stream(reply.clone()).await;
    assert_eq!(raw.matches("\"partial_json\"").count(), 1, "{raw}");
    assert_eq!(raw.matches("\"partial_json\":\"\"").count(), 1, "{raw}");
    let (fx, t) = rig(AiProvider::Anthropic, vec![reply]).await;
    run(&fx, QUESTION).await;
    let seen = t.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].args, json!({}));
}

/// The raw Anthropic stream an F answering `reply` sends to a plain chat request.
async fn raw_stream(reply: FakeReply) -> String {
    let f = FakeProvider::start(FakeScript {
        replies: vec![reply].into(),
        ..FakeScript::default()
    })
    .await;
    let addr = f.base_url().trim_start_matches("http://").to_owned();
    let body = json!({"model": "m-1", "max_tokens": 16, "stream": true,
        "messages": [{"role": "user", "content": "hi"}]})
    .to_string();
    let mut sock = tokio::net::TcpStream::connect(&addr).await.unwrap();
    let head = format!(
        "POST /v1/messages HTTP/1.0\r\nhost: {addr}\r\ncontent-type: application/json\r\n\
         content-length: {}\r\n\r\n",
        body.len()
    );
    sock.write_all(head.as_bytes()).await.unwrap();
    sock.write_all(body.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    sock.read_to_end(&mut out).await.unwrap();
    String::from_utf8(out).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_openai_calls_reach_the_tool_in_index_order() {
    let reply = tools(
        "",
        &[
            ("call_a", "list_workspaces", "{}"),
            ("call_b", "list_collections", &ws()),
        ],
    );
    let (fx, t) = rig(AiProvider::OpenAi, vec![reply]).await;
    run(&fx, QUESTION).await;
    let seen: Vec<_> = t.seen().into_iter().map(|s| (s.name, s.args)).collect();
    let want = [
        ("list_workspaces".to_owned(), json!({})),
        ("list_collections".to_owned(), json!({"workspace": "/w"})),
    ];
    assert_eq!(seen, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_ollama_calls_get_numbered_ids() {
    let (fx, _t) = rig(AiProvider::Ollama, demo()).await;
    let rounds = run(&fx, QUESTION).await;
    let ids: Vec<String> = (rounds.iter())
        .flat_map(|r| calls(&r.events))
        .map(|c| c.0)
        .collect();
    assert_eq!(ids, ["call_1", "call_2", "call_3"]);
}

/// An Ollama chat route answering one call per NDJSON line.
async fn two_line_ollama() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let body = [
        json!({"message": {"role": "assistant", "content": "", "tool_calls":
            [{"function": {"name": "list_workspaces", "arguments": {}}}]}, "done": false}),
        json!({"message": {"role": "assistant", "content": "", "tool_calls":
            [{"function": {"name": "list_collections", "arguments": {"workspace": "/w"}}}]},
            "done": false}),
        json!({"done": true}),
    ]
    .map(|v| format!("{v}\n"))
    .concat();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = sock.read(&mut chunk).await.unwrap_or(0);
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_lowercase();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = (text.lines())
                            .find_map(|l| l.strip_prefix("content-length:"))
                            .and_then(|v| v.trim().parse::<usize>().ok())
                            .unwrap_or(0);
                        if buf.len() >= end + 4 + len {
                            break;
                        }
                    }
                    if n == 0 {
                        return;
                    }
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/x-ndjson\r\n\
                     content-length: {}\r\nconnection: close\r\n\r\n",
                    body.len()
                );
                let _ = sock.write_all(head.as_bytes()).await;
                let _ = sock.write_all(body.as_bytes()).await;
            });
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_ollama_calls_on_two_lines_run_in_order() {
    let (fx, t) = rig(AiProvider::Ollama, vec![]).await;
    fx.m.enable(AiProvider::Ollama, &two_line_ollama().await);
    let events = round_one(&fx).await;
    assert!(matches!(
        events.last(),
        Some(AiEvent::AwaitingContinue { .. })
    ));
    assert_eq!(t.names(), ["list_workspaces", "list_collections"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_g_demo_ends_done_on_every_wire() {
    for provider in [
        AiProvider::Anthropic,
        AiProvider::OpenAi,
        AiProvider::Ollama,
    ] {
        let (fx, _t) = rig(provider, demo()).await;
        let rounds = run(&fx, QUESTION).await;
        assert_eq!(rounds.len(), 4, "{provider:?}");
        assert_no_400(&rounds, fx.f.requests().len());
        assert!(ends_done(&rounds[3].events), "{provider:?}");
    }
}

/// Prepares Q and sends its first round only; the events of that send.
async fn round_one(fx: &super::Fx) -> Vec<AiEvent> {
    let p = prepare(&fx.m.ai, &fx.m.engine, super::q(QUESTION))
        .await
        .unwrap();
    send(&fx.m.ai, &fx.m.engine, &p.preview_id, Some("main"))
        .await
        .1
}

async fn second_provider(format: FakeFormat) -> FakeProvider {
    FakeProvider::start(FakeScript {
        format,
        replies: vec![FakeReply::Text(vec!["Done here.".into()])].into(),
        ..FakeScript::default()
    })
    .await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_a_anthropic_round_continues_on_openai() {
    let reply = tools("Looking.", &[("toolu_1", "list_collections", &ws())]);
    let (fx, _t) = rig(AiProvider::Anthropic, vec![reply]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let events = round_one(&fx).await;
    let old = next_of(&events).clone();
    let f2 = second_provider(FakeFormat::OpenAi).await;
    fx.m.enable(AiProvider::OpenAi, &f2.base_url());
    fx.m.set_key(AiProvider::OpenAi, ANT_KEY).await;

    let (sent, _) = send(ai, e, &old.preview_id, Some("main")).await;
    assert_eq!(code(sent), "ai.preview_expired");
    let id = old.conversation_id.clone().unwrap();
    let p = ai.ai_continue(e, Some("main"), &id).await.unwrap();
    assert_eq!(p.provider, AiProvider::OpenAi);
    assert_eq!(p.round, 2);
    assert!(
        p.body_text.contains("\"tool_call_id\":\"toolu_1\""),
        "{}",
        p.body_text
    );
    let rounds = drive(&fx, p).await;
    assert!(ends_done(&rounds.last().unwrap().events));
    assert_eq!(f2.requests().len(), 1);
    assert_no_400(&rounds, f2.requests().len());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_b_ollama_round_continues_on_anthropic() {
    let reply = tools("Looking.", &[("c1", "list_collections", &ws())]);
    let (fx, _t) = rig(AiProvider::Ollama, vec![reply]).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let events = round_one(&fx).await;
    let id = next_of(&events).conversation_id.clone().unwrap();
    let f2 = second_provider(FakeFormat::Anthropic).await;
    fx.m.enable(AiProvider::Anthropic, &f2.base_url());
    fx.m.set_key(AiProvider::Anthropic, ANT_KEY).await;

    let p = ai.ai_continue(e, Some("main"), &id).await.unwrap();
    assert!(p.body_text.contains("\"id\":\"call_1\""), "{}", p.body_text);
    assert!(
        p.body_text.contains("\"tool_use_id\":\"call_1\""),
        "{}",
        p.body_text
    );
    let rounds = drive(&fx, p).await;
    let last = rounds.last().unwrap();
    assert!(ends_done(&last.events), "{:?}", last.events);
    assert_no_400(&rounds, f2.requests().len());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac39_c_one_shot_question_leaves_the_waiting_conversation() {
    let replies = vec![
        tools("Looking.", &[("c1", "list_collections", &ws())]),
        FakeReply::Text(vec!["Hello".into()]),
    ];
    let (fx, _t) = rig(AiProvider::Anthropic, replies).await;
    let (ai, e) = (&fx.m.ai, &fx.m.engine);
    let events = round_one(&fx).await;
    let x = next_of(&events).conversation_id.clone().unwrap();
    let before = ai.ai_continue(e, Some("main"), &x).await.unwrap();

    let ask = AiAsk {
        agent: false,
        conversation_id: Some(x.clone()),
        ..super::q(QUESTION)
    };
    let p = prepare(ai, e, ask).await.unwrap();
    assert_eq!(p.conversation_id, None);
    assert_eq!(p.round, 0);
    let (_, events) = send(ai, e, &p.preview_id, Some("main")).await;
    assert!(ends_done(&events), "{events:?}");

    let after = ai.ai_continue(e, Some("main"), &x).await.unwrap();
    assert_eq!(after.body_text, before.body_text);
}
