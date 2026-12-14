//! SOAP requests sent by the engine: the automatic `Content-Type` / `SOAPAction`
//! headers (overridable, disableable), their rows in `auto_headers`, and the
//! `soap.fault` warning a Fault response carries into the view, history and runs.
//!
//! Collection `Protocols` with `CurrencyConverter` (1.1) and `CurrencyConverter 12`
//! (`POST {{soapBase}}/currency.asmx`), env `Local` (`soapBase` = the SOAP fixture,
//! which records every request and answers `From>XXX<` with a 500 Fault).

use sendrook_engine::fixture::soap::{self, RecordedRequest, SoapFixture, SoapOptions};
use sendrook_engine::{CancellationToken, Engine, EngineShared, mpsc};
use sendrook_model::{
    AutoHeader, Body, Diagnostic, HistoryQuery, Id, Item, KeyValue, RawLang, Request, RequestKind,
    RunOptions, RunTarget, SendContext, SoapSpec, SoapVersion,
};
use sendrook_script::Limits;
use tempfile::TempDir;

use crate::support::{
    Fx, Reply, collection, completed, environment, request, serve_async, store, team_options, var,
    workspace,
};

const ACTION: &str = "http://example.test/currency/ConvertCurrency";

const ENVELOPE_11: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://schemas.xmlsoap.org/soap/envelope/" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

const ENVELOPE_12: &str = concat!(
    r#"<soap:Envelope xmlns:soap="http://www.w3.org/2003/05/soap-envelope" "#,
    r#"xmlns:tns="http://example.test/currency"><soap:Body><tns:ConvertCurrency>"#,
    "<tns:From>USD</tns:From><tns:To>EUR</tns:To><tns:Amount>10</tns:Amount>",
    "</tns:ConvertCurrency></soap:Body></soap:Envelope>"
);

/// `CurrencyConverter` (1.1) or `CurrencyConverter 12` as the fixture describes them.
fn converter(version: SoapVersion) -> Request {
    let (name, port, envelope) = match version {
        SoapVersion::Soap11 => ("CurrencyConverter", "CurrencyConverterSoap", ENVELOPE_11),
        SoapVersion::Soap12 => (
            "CurrencyConverter 12",
            "CurrencyConverterSoap12",
            ENVELOPE_12,
        ),
    };
    let mut r = request(name, "POST", "{{soapBase}}/currency.asmx");
    r.kind = RequestKind::Soap;
    r.body = Body::raw(RawLang::Xml, envelope);
    r.soap = Some(SoapSpec {
        wsdl: "{{soapBase}}/currency.wsdl".into(),
        service: "CurrencyConverter".into(),
        port: port.into(),
        operation: "ConvertCurrency".into(),
        version,
        action: ACTION.into(),
        ..SoapSpec::default()
    });
    r
}

/// The request with `From` = `XXX` (the fixture answers with a Fault).
fn unknown_currency(mut r: Request) -> Request {
    if let Body::Raw { text, .. } = &mut r.body {
        *text = text.replace("<tns:From>USD</tns:From>", "<tns:From>XXX</tns:From>");
    }
    r
}

struct Ws {
    fx: Fx,
    _data: TempDir,
    protocols: Id,
    id: Id,
}

/// Workspace holding `r` in collection `Protocols`, env `Local` (selected) with
/// `soapBase` = `base`.
async fn open_ws(base: &str, r: Request) -> Ws {
    let id = r.id;
    let c = collection("Protocols", vec![Item::Request(r)]);
    let protocols = c.id;
    let mut ws = workspace(vec![c]);
    let local = environment("Local", vec![var("soapBase", base)]);
    let local_id = local.id;
    ws.environments = vec![local];
    let data = tempfile::tempdir().unwrap();
    let options = team_options(&store(), data.path(), Limits::default());
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local_id).await;
    Ws {
        fx,
        _data: data,
        protocols,
        id,
    }
}

/// The SOAP fixture and a workspace sending `edit(converter(version))` to it.
async fn soap_ws(version: SoapVersion, edit: impl FnOnce(&mut Request)) -> (SoapFixture, Ws) {
    let server = soap::spawn(SoapOptions::default());
    let mut r = converter(version);
    edit(&mut r);
    let w = open_ws(&server.base(), r).await;
    (server, w)
}

/// The one `POST /currency.asmx` the fixture recorded.
fn one_post(server: &SoapFixture) -> RecordedRequest {
    let posts: Vec<_> = (server.requests().into_iter())
        .filter(|r| r.method == "POST" && r.path == "/currency.asmx")
        .collect();
    assert_eq!(posts.len(), 1, "{posts:?}");
    posts.into_iter().next().unwrap()
}

fn values(r: &RecordedRequest, name: &str) -> Vec<String> {
    (r.headers.iter())
        .filter(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
        .collect()
}

fn faults(warnings: &[Diagnostic]) -> Vec<Diagnostic> {
    (warnings.iter())
        .filter(|d| d.code == "soap.fault")
        .cloned()
        .collect()
}

/// Exactly one `soap.fault` with these `code`, `reason`, `detail` args.
fn assert_fault(warnings: &[Diagnostic], code: &str) {
    let found = faults(warnings);
    assert_eq!(found.len(), 1, "{warnings:?}");
    let args = &found[0].args;
    let arg = |k: &str| args.get(k).map(String::as_str);
    assert_eq!(arg("code"), Some(code), "{args:?}");
    assert_eq!(arg("reason"), Some("Unknown currency XXX"), "{args:?}");
    assert_eq!(arg("detail"), Some("<code>E42</code>"), "{args:?}");
}

impl Ws {
    async fn send(&self) {
        completed(self.fx.send(self.id).await.unwrap());
    }

    async fn send_tab(&self) -> sendrook_model::ResponseView {
        (self.fx.engine)
            .send_for_tab(
                "t",
                self.id,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("cancelled")
    }

    async fn auto_headers(&self) -> Vec<AutoHeader> {
        self.fx.engine.auto_headers(self.id).await.unwrap()
    }

    /// Warnings of the only history entry of the request.
    async fn history_warnings(&self) -> Vec<Diagnostic> {
        let engine = &self.fx.engine;
        engine.history_idle().await;
        let page = engine
            .history_list(HistoryQuery {
                text: None,
                request_id: Some(self.id),
                before: None,
                limit: 0,
            })
            .await
            .unwrap();
        assert_eq!(page.entries.len(), 1, "{:?}", page.entries);
        engine
            .history_get(page.entries[0].id)
            .await
            .unwrap()
            .warnings
    }

    /// Warnings of every item of a run of `Protocols`.
    async fn run_warnings(&self) -> Vec<Diagnostic> {
        let (tx, mut rx) = mpsc::channel(64);
        tokio::spawn(async move { while rx.recv().await.is_some() {} });
        let report = (self.fx.engine)
            .run_collection(
                RunTarget::Item(self.protocols),
                RunOptions::default(),
                tx,
                CancellationToken::new(),
            )
            .await
            .unwrap();
        let items: Vec<_> = report.iterations.iter().flat_map(|i| &i.items).collect();
        assert_eq!(items.len(), 1, "{items:?}");
        items[0].warnings.clone()
    }
}

// ---------------------------------------------------------------- headers

#[tokio::test]
async fn ac21_a_soap11_sends_text_xml_and_quoted_soapaction_with_the_envelope() {
    let (server, w) = soap_ws(SoapVersion::Soap11, |_| {}).await;
    w.send().await;
    let got = one_post(&server);
    assert_eq!(values(&got, "content-type"), ["text/xml; charset=utf-8"]);
    assert_eq!(values(&got, "soapaction"), [format!("\"{ACTION}\"")]);
    assert_eq!(got.body, ENVELOPE_11);
}

#[tokio::test]
async fn ac21_b_soap12_sends_action_in_content_type_and_no_soapaction() {
    let (server, w) = soap_ws(SoapVersion::Soap12, |_| {}).await;
    w.send().await;
    let got = one_post(&server);
    assert_eq!(
        values(&got, "content-type"),
        [format!(
            "application/soap+xml; charset=utf-8; action=\"{ACTION}\""
        )]
    );
    assert!(values(&got, "soapaction").is_empty(), "{:?}", got.headers);
    assert_eq!(got.body, ENVELOPE_12);
}

#[tokio::test]
async fn ac21_c_empty_action_sends_empty_soapaction_or_no_action_parameter() {
    let no_action = |r: &mut Request| r.soap.as_mut().unwrap().action.clear();

    let (server, w) = soap_ws(SoapVersion::Soap11, no_action).await;
    w.send().await;
    let got = one_post(&server);
    assert_eq!(values(&got, "soapaction"), ["\"\""]);
    assert_eq!(values(&got, "content-type"), ["text/xml; charset=utf-8"]);

    let (server, w) = soap_ws(SoapVersion::Soap12, no_action).await;
    w.send().await;
    let got = one_post(&server);
    assert_eq!(
        values(&got, "content-type"),
        ["application/soap+xml; charset=utf-8"]
    );
    assert!(values(&got, "soapaction").is_empty(), "{:?}", got.headers);
}

#[tokio::test]
async fn ac21_d_enabled_user_content_type_is_the_only_one_sent() {
    let (server, w) = soap_ws(SoapVersion::Soap11, |r| {
        r.headers = vec![KeyValue::new("Content-Type", "application/xml")];
    })
    .await;
    w.send().await;
    let got = one_post(&server);
    assert_eq!(values(&got, "content-type"), ["application/xml"]);
    assert_eq!(values(&got, "soapaction"), [format!("\"{ACTION}\"")]);
}

#[tokio::test]
async fn ac21_e_disabled_soapaction_is_not_sent() {
    let (server, w) = soap_ws(SoapVersion::Soap11, |r| {
        r.disabled_auto_headers = vec!["SOAPAction".into()];
    })
    .await;
    w.send().await;
    let got = one_post(&server);
    assert!(values(&got, "soapaction").is_empty(), "{:?}", got.headers);
    assert_eq!(values(&got, "content-type"), ["text/xml; charset=utf-8"]);
}

#[tokio::test]
async fn ac21_f_auto_headers_show_the_soap_rows() {
    let (_server, w) = soap_ws(SoapVersion::Soap11, |_| {}).await;
    let rows = w.auto_headers().await;
    let row = |name: &str| {
        let found: Vec<_> = (rows.iter())
            .filter(|r| r.name.eq_ignore_ascii_case(name))
            .collect();
        assert_eq!(found.len(), 1, "{name}: {rows:?}");
        found[0].clone()
    };
    let ct = row("Content-Type");
    assert_eq!(
        ct.value.as_deref(),
        Some("text/xml; charset=utf-8"),
        "{rows:?}"
    );
    assert!(!ct.disabled && !ct.overridden, "{ct:?}");
    let action = row("SOAPAction");
    let quoted = format!("\"{ACTION}\"");
    assert_eq!(action.value.as_deref(), Some(quoted.as_str()), "{rows:?}");
    assert!(!action.disabled && !action.overridden, "{action:?}");
    assert!(
        !(rows.iter()).any(|r| r.value.as_deref() == Some("application/xml")),
        "{rows:?}"
    );
}

// ---------------------------------------------------------------- faults

#[tokio::test]
async fn ac21_g_fault_response_carries_soap_fault_in_response_view() {
    let (_server, w) = soap_ws(SoapVersion::Soap11, |r| *r = unknown_currency(r.clone())).await;
    let view = w.send_tab().await;
    assert_eq!(view.status, 500);
    assert_fault(&view.warnings, "soap:Client");

    let (_server, w) = soap_ws(SoapVersion::Soap12, |r| *r = unknown_currency(r.clone())).await;
    let view = w.send_tab().await;
    assert_eq!(view.status, 500);
    assert_fault(&view.warnings, "soap:Sender");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_h_same_soap_fault_in_history_and_run_report() {
    let (_server, w) = soap_ws(SoapVersion::Soap11, |r| *r = unknown_currency(r.clone())).await;
    w.send_tab().await;
    assert_fault(&w.history_warnings().await, "soap:Client");
    assert_fault(&w.run_warnings().await, "soap:Client");
}

#[tokio::test]
async fn ac21_i_ok_envelope_and_plain_text_carry_no_soap_fault() {
    let (_server, w) = soap_ws(SoapVersion::Soap11, |_| {}).await;
    let view = w.send_tab().await;
    assert_eq!(view.status, 200);
    assert!(faults(&view.warnings).is_empty(), "{:?}", view.warnings);

    let plain =
        serve_async(|_| Reply::new(200, "hello").header("Content-Type", "text/plain")).await;
    let w = open_ws(&plain.base, converter(SoapVersion::Soap11)).await;
    let view = w.send_tab().await;
    assert_eq!(view.status, 200);
    assert!(faults(&view.warnings).is_empty(), "{:?}", view.warnings);
}
