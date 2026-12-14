//! AC-20.a–i, k: `Engine::soap_operations` / `soap_envelope` (fetch through the send
//! pipeline, cache, auth per origin, proxy, files under the root, errors).
//! (AC-20.j: [manual], a real public WSDL.)

use sendrook_engine::fixture::soap::SoapOptions;
use sendrook_model::{Auth, RequestEdit, SendContext, SoapServices, SoapVersion};
use sendrook_soap::envelope::skeleton;

use super::support::*;
use crate::support::{Reply, proxy, serve};

const DOCS: [&str; 3] = ["/currency.wsdl", "/types.xsd", "/common.xsd"];

fn ctx() -> SendContext {
    SendContext::default()
}

async fn operations(fx: &Fx, refresh: bool) -> SoapServices {
    fx.engine
        .soap_operations(fx.ids.currency, &ctx(), refresh)
        .await
        .unwrap_or_else(|e| panic!("soap_operations: {} {:?}", e.code(), e.args()))
}

/// GETs of each sample document on the SOAP fixture.
fn gets(fx: &Fx) -> [usize; 3] {
    DOCS.map(|p| fx.soap_hits("GET", p).len())
}

fn two_ports(s: &SoapServices) {
    assert_eq!(s.services.len(), 1, "{s:?}");
    let ports: Vec<(&str, SoapVersion)> = s.services[0]
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.version))
        .collect();
    assert_eq!(
        ports,
        [
            ("CurrencyConverterSoap", SoapVersion::Soap11),
            ("CurrencyConverterSoap12", SoapVersion::Soap12)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_operations_fetch_each_document_once() {
    let fx = fx().await;
    let s = operations(&fx, false).await;
    two_ports(&s);
    let convert = s.services[0].ports[0]
        .operations
        .iter()
        .find(|o| o.name == "ConvertCurrency")
        .expect("ConvertCurrency");
    assert_eq!(convert.action, ACTION);
    assert_eq!(gets(&fx), [1, 1, 1]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_console_entry_per_get_no_history() {
    let fx = fx().await;
    let console = fx.console().len();
    let history = fx.history_count().await;
    operations(&fx, false).await;
    eventually(
        || fx.console().len() >= console + 3,
        "three console entries",
    )
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(fx.console().len(), console + 3);
    assert_eq!(fx.history_count().await, history);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_cache_refresh_and_reopen() {
    let fx = fx().await;
    operations(&fx, false).await;
    operations(&fx, false).await;
    assert_eq!(gets(&fx), [1, 1, 1]);
    operations(&fx, true).await;
    assert_eq!(gets(&fx), [2, 2, 2]);
    fx.engine.open_workspace(&fx.root).await.unwrap();
    fx.engine
        .select_environment(Some(fx.ids.local))
        .await
        .unwrap();
    operations(&fx, false).await;
    assert_eq!(gets(&fx), [3, 3, 3]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_wsdl_location_is_interpolated() {
    let fx = fx().await;
    let saved = fx.request(fx.ids.currency).await;
    assert_eq!(
        saved.soap.as_ref().unwrap().wsdl,
        "{{soapBase}}/currency.wsdl"
    );
    operations(&fx, false).await;
    assert_eq!(fx.soap_hits("GET", "/currency.wsdl").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_e_basic_auth_sent_on_every_get() {
    let fx = fx_full(
        Setup {
            soap: SoapOptions {
                basic: Some(("u", "p")),
                ..SoapOptions::default()
            },
            ..Setup::default()
        },
        |_, _| {},
    )
    .await;
    fx.edit(fx.ids.currency, RequestEdit::Auth(basic("u", "p")))
        .await;
    operations(&fx, false).await;
    let hits = fx.soap.requests();
    let docs: Vec<_> = hits.iter().filter(|h| h.method == "GET").collect();
    assert_eq!(docs.len(), 3, "{hits:?}");
    for h in docs {
        assert_eq!(
            values(&h.headers, "authorization"),
            ["Basic dTpw"],
            "{}",
            h.path
        );
    }

    fx.edit(fx.ids.currency, RequestEdit::Auth(Auth::None))
        .await;
    let (code, args) = err_of(
        fx.engine
            .soap_operations(fx.ids.currency, &ctx(), true)
            .await,
    );
    assert_eq!(code, "soap.wsdl_fetch_failed");
    assert_eq!(arg(&args, "status"), Some("401"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_f_request_proxy_carries_the_wsdl_get() {
    let fx = fx().await;
    let px = proxy(None);
    fx.settings(fx.ids.currency, |s| s.proxy = Some(px.url.clone()))
        .await;
    operations(&fx, false).await;
    let wsdl = format!("{}/currency.wsdl", fx.soap.base());
    assert!(
        px.log()
            .iter()
            .any(|h| h.method == "GET" && h.target == wsdl),
        "{:?}",
        px.log()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_g_file_wsdl_and_outside_root() {
    let fx = fx().await;
    let s = fx
        .engine
        .soap_operations(fx.ids.currency_file, &ctx(), false)
        .await
        .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    two_ports(&s);
    assert!(fx.soap.requests().is_empty(), "{:?}", fx.soap.requests());

    std::fs::write(
        fx.root.parent().unwrap().join("outside.wsdl"),
        CURRENCY_WSDL_TEXT,
    )
    .unwrap();
    fx.soap_spec(fx.ids.currency_file, |s| s.wsdl = "../outside.wsdl".into())
        .await;
    let (code, _) = err_of(
        fx.engine
            .soap_operations(fx.ids.currency_file, &ctx(), true)
            .await,
    );
    assert_eq!(code, "workspace.path_outside");
}

const CURRENCY_WSDL_TEXT: &str = sendrook_soap::fixture::CURRENCY_WSDL;

#[tokio::test(flavor = "multi_thread")]
async fn ac20_h_missing_document_and_empty_location() {
    let fx = fx().await;
    fx.soap_spec(fx.ids.currency, |s| {
        s.wsdl = "{{soapBase}}/missing.wsdl".into()
    })
    .await;
    let (code, args) = err_of(
        fx.engine
            .soap_operations(fx.ids.currency, &ctx(), false)
            .await,
    );
    assert_eq!(code, "soap.wsdl_fetch_failed");
    assert_eq!(arg(&args, "status"), Some("404"));
    assert_eq!(
        arg(&args, "location"),
        Some(format!("{}/missing.wsdl", fx.soap.base()).as_str())
    );

    fx.soap_spec(fx.ids.currency, |s| s.wsdl = String::new())
        .await;
    let (code, _) = err_of(
        fx.engine
            .soap_operations(fx.ids.currency, &ctx(), false)
            .await,
    );
    assert_eq!(code, "soap.wsdl_missing");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_i_envelope_is_the_skeleton() {
    let fx = fx().await;
    let xml = fx
        .engine
        .soap_envelope(
            fx.ids.currency,
            &ctx(),
            "CurrencyConverter",
            "CurrencyConverterSoap",
            "ConvertCurrency",
        )
        .await
        .unwrap_or_else(|e| panic!("{} {:?}", e.code(), e.args()));
    let expected = skeleton(
        &sample_wsdl(&fx.soap.base()),
        "CurrencyConverter",
        "CurrencyConverterSoap",
        "ConvertCurrency",
    )
    .unwrap();
    assert_eq!(xml, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_k_authorization_only_to_the_request_origin() {
    // Fixture B (Basic u/p) serves types.xsd / common.xsd; server A serves a WSDL that
    // imports B's types.xsd and is the origin of the request URL and of the WSDL.
    let fx = fx_full(
        Setup {
            soap: SoapOptions {
                basic: Some(("u", "p")),
                ..SoapOptions::default()
            },
            ..Setup::default()
        },
        |_, _| {},
    )
    .await;
    let b = fx.soap.base();
    let wsdl = CURRENCY_WSDL_TEXT.replace("{{address}}", &b).replace(
        "location=\"types.xsd\"",
        &format!("location=\"{b}/types.xsd\""),
    );
    let a = serve(move |_| {
        Reply::new(200, wsdl.clone()).header("Content-Type", "text/xml; charset=utf-8")
    });
    fx.edit(
        fx.ids.currency,
        RequestEdit::Url(format!("{}/currency.asmx", a.base)),
    )
    .await;
    fx.soap_spec(fx.ids.currency, |s| {
        s.wsdl = format!("{}/currency.wsdl", a.base)
    })
    .await;
    fx.edit(fx.ids.currency, RequestEdit::Auth(basic("u", "p")))
        .await;
    let _ = fx
        .engine
        .soap_operations(fx.ids.currency, &ctx(), false)
        .await;
    let to_a = a.hits();
    assert_eq!(to_a.len(), 1, "{to_a:?}");
    assert_eq!(
        to_a[0].header("authorization").as_deref(),
        Some("Basic dTpw")
    );
    let to_b = fx.soap_hits("GET", "/types.xsd");
    assert_eq!(to_b.len(), 1, "{:?}", fx.soap.requests());
    assert!(values(&to_b[0].headers, "authorization").is_empty());
}
