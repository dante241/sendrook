//! AC-21.a–i: sending SOAP requests: automatic `Content-Type` / `SOAPAction`, user
//! overrides, Faults as `soap.fault` warnings (response, run report, history).
//! (AC-21.h, CLI stderr: `sendrook-cli` `m8b::cli`.)

use sendrook_engine::{CancellationToken, ExecutionResult, mpsc};
use sendrook_model::{Diagnostic, Id, RequestEdit, Response, RunTarget, SendContext, SoapVersion};

use super::skip::run_options;
use super::support::*;
use crate::support::{Reply, serve};

const XML11: &str = "text/xml; charset=utf-8";
const XML12: &str = "application/soap+xml; charset=utf-8";

fn quoted_action() -> String {
    format!("\"{ACTION}\"")
}

async fn send(fx: &Fx, id: Id) -> (Response, Vec<Diagnostic>) {
    match fx
        .engine
        .execute(id, SendContext::default(), CancellationToken::new())
        .await
        .unwrap_or_else(|e| panic!("send failed: {} {:?}", e.code(), e.args()))
    {
        ExecutionResult::Completed {
            response, warnings, ..
        } => (response, warnings),
        ExecutionResult::Cancelled => panic!("cancelled"),
    }
}

/// The only POST the SOAP fixture got.
fn one_post(fx: &Fx) -> sendrook_engine::fixture::soap::RecordedRequest {
    let posts = fx.soap_hits("POST", "/currency.asmx");
    assert_eq!(posts.len(), 1, "{posts:?}");
    posts.into_iter().next().unwrap()
}

fn fault_of(warnings: &[Diagnostic]) -> &Diagnostic {
    let faults = with_code(warnings, "soap.fault");
    assert_eq!(faults.len(), 1, "{warnings:?}");
    faults[0]
}

async fn unknown_currency(fx: &Fx, id: Id, version: SoapVersion) {
    fx.edit(
        id,
        RequestEdit::Body(sendrook_model::Body::raw(
            sendrook_model::RawLang::Xml,
            envelope(version, "XXX", "EUR", "10"),
        )),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_a_soap11_headers_and_body() {
    let fx = fx().await;
    let (response, _) = send(&fx, fx.ids.currency).await;
    assert_eq!(response.status, 200);
    let post = one_post(&fx);
    assert_eq!(values(&post.headers, "content-type"), [XML11]);
    assert_eq!(values(&post.headers, "soapaction"), [quoted_action()]);
    assert_eq!(post.body, envelope(SoapVersion::Soap11, "USD", "EUR", "10"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_soap12_action_in_content_type() {
    let fx = fx().await;
    send(&fx, fx.ids.currency_12).await;
    let post = one_post(&fx);
    assert_eq!(
        values(&post.headers, "content-type"),
        [format!("{XML12}; action={}", quoted_action())]
    );
    assert!(values(&post.headers, "soapaction").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_c_empty_action() {
    let fx = fx().await;
    fx.soap_spec(fx.ids.currency, |s| s.action = String::new())
        .await;
    send(&fx, fx.ids.currency).await;
    assert_eq!(values(&one_post(&fx).headers, "soapaction"), ["\"\""]);

    let fx = super::support::fx().await;
    fx.soap_spec(fx.ids.currency_12, |s| s.action = String::new())
        .await;
    send(&fx, fx.ids.currency_12).await;
    assert_eq!(values(&one_post(&fx).headers, "content-type"), [XML12]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_user_content_type_wins() {
    let fx = fx().await;
    fx.edit(
        fx.ids.currency,
        RequestEdit::Headers(vec![kv("Content-Type", "application/xml")]),
    )
    .await;
    send(&fx, fx.ids.currency).await;
    assert_eq!(
        values(&one_post(&fx).headers, "content-type"),
        ["application/xml"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_e_disabled_soapaction_not_sent() {
    let fx = fx().await;
    fx.edit(
        fx.ids.currency,
        RequestEdit::DisabledAutoHeaders(vec!["SOAPAction".into()]),
    )
    .await;
    send(&fx, fx.ids.currency).await;
    assert!(values(&one_post(&fx).headers, "soapaction").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_f_auto_header_rows() {
    let fx = fx().await;
    let rows = fx.engine.auto_headers(fx.ids.currency).await.unwrap();
    let value = |name: &str| {
        rows.iter()
            .filter(|h| h.name.eq_ignore_ascii_case(name))
            .map(|h| h.value.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(value("Content-Type"), [Some(XML11.to_string())], "{rows:?}");
    assert_eq!(value("SOAPAction"), [Some(quoted_action())], "{rows:?}");
    assert!(
        !rows
            .iter()
            .any(|h| h.value.as_deref() == Some("application/xml")),
        "{rows:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_g_fault_becomes_a_warning() {
    let fx = fx().await;
    unknown_currency(&fx, fx.ids.currency, SoapVersion::Soap11).await;
    let (response, warnings) = send(&fx, fx.ids.currency).await;
    assert_eq!(response.status, 500);
    let f = fault_of(&warnings);
    assert_eq!(arg(&f.args, "code"), Some("soap:Client"));
    assert_eq!(arg(&f.args, "reason"), Some("Unknown currency XXX"));
    assert_eq!(arg(&f.args, "detail"), Some("<code>E42</code>"));

    unknown_currency(&fx, fx.ids.currency_12, SoapVersion::Soap12).await;
    let (response, warnings) = send(&fx, fx.ids.currency_12).await;
    assert_eq!(response.status, 500);
    assert_eq!(arg(&fault_of(&warnings).args, "code"), Some("soap:Sender"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_h_fault_in_run_report_and_history() {
    let fx = fx_with(|ws, ids| {
        req_mut(ws, ids.currency).body = sendrook_model::Body::raw(
            sendrook_model::RawLang::Xml,
            envelope(SoapVersion::Soap11, "XXX", "EUR", "10"),
        );
    })
    .await;
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let report = fx
        .engine
        .run_collection(
            RunTarget::Item(fx.ids.protocols),
            run_options(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let item = report.iterations[0]
        .items
        .iter()
        .find(|i| i.request_id == fx.ids.currency)
        .expect("CurrencyConverter item");
    assert_eq!(
        arg(&fault_of(&item.warnings).args, "code"),
        Some("soap:Client")
    );

    // A run records no history (`run_collection` keeps history untouched); the history
    // entry comes from the user's send of the same request.
    let before = fx.history_count().await;
    fx.engine
        .send_for_tab(
            "t",
            fx.ids.currency,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("cancelled");
    let new = fx.new_entries(before).await;
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!(new[0].request_id, fx.ids.currency, "{new:?}");
    let entry = fx.engine.history_get(new[0].id).await.unwrap();
    assert_eq!(
        arg(&fault_of(&entry.warnings).args, "reason"),
        Some("Unknown currency XXX")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_i_no_fault_on_success_or_plain_text() {
    let fx = fx().await;
    let (response, warnings) = send(&fx, fx.ids.currency).await;
    assert_eq!(response.status, 200);
    assert!(
        with_code(&warnings, "soap.fault").is_empty(),
        "{warnings:?}"
    );

    let srv = serve(|_| Reply::new(200, "hello").header("Content-Type", "text/plain"));
    fx.edit(
        fx.ids.currency,
        RequestEdit::Url(format!("{}/currency.asmx", srv.base)),
    )
    .await;
    let (response, warnings) = send(&fx, fx.ids.currency).await;
    assert_eq!(response.status, 200);
    assert_eq!(srv.count(), 1);
    assert!(
        with_code(&warnings, "soap.fault").is_empty(),
        "{warnings:?}"
    );
}
