//! MQTT and SOAP codes: registered with their arguments in `en`/`vi` `errors.ftl`
//! (AC-25.b); `Engine::send` refuses a `mqtt` request (AC-16.b); the run skip text
//! names HTTP, GraphQL and SOAP (AC-16.g).

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_engine::{CancellationToken, ERROR_CODES, Engine, EngineError, WARNING_CODES};
use sendrook_model::{
    MqttSpec, MqttSubscription, NewItem, ParentRef, RequestEdit, RequestKind, SendContext,
    WorkspaceTemplate,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Contract codes with the arguments their translation uses; `true` = error code.
const CODES: &[(&str, bool, &[&str])] = &[
    ("mqtt.connect_refused", true, &["code", "reason"]),
    ("mqtt.connack_timeout", true, &["ms"]),
    ("mqtt.packet_invalid", true, &["preview"]),
    ("mqtt.payload_too_large", true, &["bytes", "max"]),
    ("mqtt.ping_timeout", true, &["ms"]),
    ("mqtt.topic_invalid", true, &["topic"]),
    ("mqtt.filter_invalid", true, &["filter"]),
    ("mqtt.qos_invalid", true, &["qos"]),
    ("mqtt.client_id_required", true, &[]),
    ("mqtt.auth_unsupported", false, &["auth"]),
    ("mqtt.version_fallback", false, &[]),
    ("mqtt.publish_lost", false, &["packet_id"]),
    (
        "soap.wsdl_invalid",
        true,
        &["location", "line", "column", "message"],
    ),
    ("soap.wsdl_unsupported", true, &["feature"]),
    ("soap.wsdl_fetch_failed", true, &["location", "status"]),
    ("soap.wsdl_too_large", true, &["bytes", "max"]),
    ("soap.wsdl_missing", true, &[]),
    ("soap.operation_not_found", true, &["operation"]),
    ("soap.no_soap_port", true, &[]),
    ("soap.fault", false, &["code", "reason", "detail"]),
];

/// The full text of message `key` in `ftl`, including its indented lines.
fn message<'a>(ftl: &'a str, key: &str) -> Option<Vec<&'a str>> {
    let mut lines = ftl.lines().skip_while(|l| {
        l.starts_with(' ') || l.split_once('=').is_none_or(|(k, _)| k.trim() != key)
    });
    let first = lines.next()?;
    let rest = lines.take_while(|l| l.starts_with(' '));
    Some([first].into_iter().chain(rest).collect())
}

fn ftl(lang: &str) -> String {
    fs::read_to_string(repo_root().join(format!("locales/{lang}/errors.ftl"))).unwrap()
}

#[test]
fn ac25_b_new_codes_listed_with_args_in_en_and_vi() {
    for lang in ["en", "vi"] {
        let ftl = ftl(lang);
        for (code, error, args) in CODES {
            let list = if *error { ERROR_CODES } else { WARNING_CODES };
            assert!(list.contains(code), "{code} not listed");
            let key = code.replace('.', "-");
            let text = message(&ftl, &key).unwrap_or_else(|| panic!("{lang} has no `{key}`"));
            let text = text.join("\n");
            for arg in *args {
                assert!(
                    text.contains(&format!("${arg}")),
                    "{lang} {code} lacks ${arg}"
                );
            }
        }
    }
}

#[test]
fn ac16_g_run_kind_skipped_names_http_graphql_and_soap() {
    for lang in ["en", "vi"] {
        let ftl = ftl(lang);
        let text = message(&ftl, "run-kind_skipped")
            .unwrap_or_else(|| panic!("{lang} has no `run-kind_skipped`"))
            .join("\n");
        for name in ["HTTP", "GraphQL", "SOAP"] {
            assert!(text.contains(name), "{lang} lacks {name}: {text}");
        }
    }
}

fn code_and_kind(r: Result<impl std::fmt::Debug, EngineError>) -> (String, Option<String>) {
    let e = r.expect_err("send must refuse");
    (e.code().to_owned(), e.args().get("kind").cloned())
}

#[tokio::test]
async fn ac16_b_engine_send_refuses_mqtt() {
    let dir = tempfile::tempdir().unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let root = dir.path().join("ws");
    engine
        .create_workspace(&root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (protocols, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Protocols", None)
        .await
        .unwrap();
    let (sensors, _) = engine
        .create_request(
            ParentRef::Collection(protocols),
            "Sensors",
            None,
            RequestKind::Mqtt,
        )
        .await
        .unwrap();
    let url = RequestEdit::Url("mqtt://127.0.0.1:1".into());
    engine.edit_request(sensors, url).await.unwrap();
    let spec = MqttSpec {
        subscriptions: vec![MqttSubscription {
            filter: "sensors/#".into(),
            qos: 1,
        }],
        ..MqttSpec::default()
    };
    let edit = RequestEdit::Mqtt(Some(spec));
    engine.edit_request(sensors, edit).await.unwrap();

    let want = ("send.kind_unsupported".to_owned(), Some("mqtt".to_owned()));
    let ctx = SendContext::default();
    let sent = engine
        .execute(sensors, ctx.clone(), CancellationToken::new())
        .await;
    assert_eq!(code_and_kind(sent), want);
    let tab = engine.send_for_tab("t", sensors, ctx, CancellationToken::new());
    assert_eq!(code_and_kind(tab.await), want);
}
