//! The WSDL of a SOAP request: services, ports and operations loaded through the
//! engine (each document fetched like the request, cached) and the sample envelope.

use sendrook_engine::fixture::soap::{self, SoapFixture, SoapOptions};
use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared};
use sendrook_i18n::Translator;
use sendrook_model::{
    Auth, HistoryQuery, HostClientCert, Id, Item, KeyValue, NetworkSettings, ProxyMode, Request,
    RequestKind, SendContext, SoapServices, SoapSpec, SoapStyle, SoapVersion,
};
use sendrook_script::Limits;
use sendrook_soap::envelope;
use sendrook_soap::error::SoapError;
use sendrook_soap::fixture::{COMMON_XSD, CURRENCY_WSDL, TYPES_XSD};
use sendrook_soap::wsdl::{Loader, Location};
use tempfile::TempDir;

use crate::support::{
    Fx, Reply, b64, basic, ca, collection, console, environment, leaf, proxy, request, serve_async,
    store, team_options, tls_server_reply, var, workspace,
};

const NS: &str = "http://example.test/currency";

/// A `kind: soap` request `POST {{soapBase}}/currency.asmx` whose `soap.wsdl` is `wsdl`.
fn soap_request(name: &str, wsdl: &str) -> Request {
    let mut r = request(name, "POST", "{{soapBase}}/currency.asmx");
    r.kind = RequestKind::Soap;
    r.soap = Some(SoapSpec {
        wsdl: wsdl.into(),
        service: "CurrencyConverter".into(),
        port: "CurrencyConverterSoap".into(),
        operation: "ConvertCurrency".into(),
        action: format!("{NS}/ConvertCurrency"),
        ..SoapSpec::default()
    });
    r
}

/// Workspace with collection `Protocols` holding `requests`, env `Local` (selected,
/// `soapBase` = `base`), env `Other` (`soapBase` = `other_base`) and the sample WSDL
/// copied to `wsdl/` with `{{address}}` = `base`.
struct Ws {
    fx: Fx,
    _data: TempDir,
    local: Id,
    other: Id,
    ids: Vec<(String, Id)>,
}

async fn open_ws(base: &str, requests: Vec<Request>) -> Ws {
    open_ws_with(base, base, requests, None, vec![]).await
}

/// [`open_ws`] with `Other` on `other_base`, the user's network settings and the
/// collection's header rows.
async fn open_ws_with(
    base: &str,
    other_base: &str,
    requests: Vec<Request>,
    network: Option<NetworkSettings>,
    headers: Vec<KeyValue>,
) -> Ws {
    let ids = (requests.iter()).map(|r| (r.name.clone(), r.id)).collect();
    let mut c = collection(
        "Protocols",
        requests.into_iter().map(Item::Request).collect(),
    );
    c.headers = headers;
    let mut ws = workspace(vec![c]);
    let local = environment("Local", vec![var("soapBase", base)]);
    let other = environment("Other", vec![var("soapBase", other_base)]);
    let (local_id, other_id) = (local.id, other.id);
    ws.environments = vec![local, other];
    let data = tempfile::tempdir().unwrap();
    let options = sendrook_engine::SharedOptions {
        network,
        ..team_options(&store(), data.path(), Limits::default())
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    let dir = fx.path("wsdl");
    std::fs::create_dir_all(&dir).unwrap();
    for (file, text) in [
        ("currency.wsdl", CURRENCY_WSDL),
        ("types.xsd", TYPES_XSD),
        ("common.xsd", COMMON_XSD),
    ] {
        std::fs::write(dir.join(file), text.replace("{{address}}", base)).unwrap();
    }
    fx.select(local_id).await;
    Ws {
        fx,
        _data: data,
        local: local_id,
        other: other_id,
        ids,
    }
}

impl Ws {
    fn id(&self, name: &str) -> Id {
        (self.ids.iter()).find(|(n, _)| n == name).unwrap().1
    }

    async fn operations(&self, name: &str, refresh: bool) -> Result<SoapServices, EngineError> {
        (self.fx.engine)
            .soap_operations(self.id(name), &SendContext::default(), refresh)
            .await
    }

    async fn history_len(&self) -> usize {
        let engine = &self.fx.engine;
        engine.history_idle().await;
        (engine.history_list(HistoryQuery {
            text: None,
            request_id: None,
            before: None,
            limit: 0,
        }))
        .await
        .unwrap()
        .entries
        .len()
    }
}

/// The paths of the GETs `server` recorded, in order.
fn gets(server: &SoapFixture) -> Vec<String> {
    (server.requests().into_iter())
        .filter(|r| r.method == "GET")
        .map(|r| r.path)
        .collect()
}

fn arg(e: &EngineError, key: &str) -> String {
    e.args()
        .get(key)
        .cloned()
        .unwrap_or_else(|| panic!("no {key} in {} {:?}", e.code(), e.args()))
}

/// The two SOAP ports of the sample WSDL, as AC-17.b/c describe them.
fn assert_currency_services(s: &SoapServices, base: &str) {
    assert_eq!(s.services.len(), 1, "{s:?}");
    let service = &s.services[0];
    assert_eq!(service.name, "CurrencyConverter");
    let ports: Vec<(&str, SoapVersion)> = (service.ports.iter())
        .map(|p| (p.name.as_str(), p.version))
        .collect();
    assert_eq!(
        ports,
        [
            ("CurrencyConverterSoap", SoapVersion::Soap11),
            ("CurrencyConverterSoap12", SoapVersion::Soap12),
        ]
    );
    assert_eq!(service.ports[0].address, format!("{base}/currency.asmx"));
    for port in &service.ports {
        let op = |name: &str| {
            (port.operations.iter())
                .find(|o| o.name == name)
                .unwrap_or_else(|| panic!("no {name} in {}", port.name))
        };
        let convert = op("ConvertCurrency");
        assert_eq!(convert.action, format!("{NS}/ConvertCurrency"));
        assert_eq!(convert.style, SoapStyle::Document);
        assert_eq!(convert.input, format!("{{{NS}}}ConvertCurrency"));
        let list = op("ListCurrencies");
        assert_eq!(list.action, "");
        assert_eq!(list.style, SoapStyle::Rpc);
    }
}

fn sorted(mut paths: Vec<String>) -> Vec<String> {
    paths.sort();
    paths
}

const THREE: [&str; 3] = ["/common.xsd", "/currency.wsdl", "/types.xsd"];

// ---------------------------------------------------------------- AC-20

#[tokio::test]
async fn ac20_a_services_from_the_wsdl_and_its_imports_each_fetched_once() {
    let server = soap::spawn(SoapOptions::default());
    let base = server.base();
    let w = open_ws(
        &base,
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
    )
    .await;
    let services = w.operations("CurrencyConverter", false).await.unwrap();
    assert_currency_services(&services, &base);
    assert_eq!(sorted(gets(&server)), THREE);
    assert_eq!(server.requests().len(), 3, "{:?}", server.requests());
}

#[tokio::test]
async fn ac20_b_one_console_entry_per_get_and_no_history_entry() {
    let server = soap::spawn(SoapOptions::default());
    let w = open_ws(
        &server.base(),
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
    )
    .await;
    // A send from a tab is recorded, so the history is live.
    (w.fx.engine)
        .send_for_tab(
            "t",
            w.id("CurrencyConverter"),
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let history = w.history_len().await;
    assert_eq!(history, 1);
    let entries = console(&w.fx.engine).len();
    w.operations("CurrencyConverter", false).await.unwrap();
    let all = console(&w.fx.engine);
    assert_eq!(all.len(), entries + 3);
    // One entry per GET: each new entry is a GET of one of the three documents.
    let mut got: Vec<String> = (all[entries..].iter())
        .map(|e| {
            let sent = e.sent.as_ref().expect("entry without sent request");
            assert_eq!(sent.method, "GET", "{e:?}");
            let path = sent.url.rsplit_once('/').unwrap().1;
            format!("/{path}")
        })
        .collect();
    got.sort();
    assert_eq!(got, THREE);
    assert_eq!(w.history_len().await, history);
}

#[tokio::test]
async fn ac20_c_cache_refresh_and_reopened_workspace() {
    let server = soap::spawn(SoapOptions::default());
    let w = open_ws(
        &server.base(),
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
    )
    .await;
    let first = w.operations("CurrencyConverter", false).await.unwrap();
    let again = w.operations("CurrencyConverter", false).await.unwrap();
    assert_eq!(gets(&server).len(), 3, "{:?}", gets(&server));
    assert_eq!(again, first);

    w.operations("CurrencyConverter", true).await.unwrap();
    assert_eq!(gets(&server).len(), 6, "{:?}", gets(&server));

    w.fx.engine.open_workspace(w.fx.root()).await.unwrap();
    w.fx.select(w.local).await;
    w.operations("CurrencyConverter", false).await.unwrap();
    assert_eq!(gets(&server).len(), 9, "{:?}", gets(&server));
}

/// `Local` points `soapBase` at the server; `Other` (selected later) at a second one.
#[tokio::test]
async fn ac20_d_wsdl_location_is_interpolated_with_the_selected_environment() {
    let server = soap::spawn(SoapOptions::default());
    let other_server = soap::spawn(SoapOptions::default());
    let w = open_ws_with(
        &server.base(),
        &other_server.base(),
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
        None,
        vec![],
    )
    .await;
    w.operations("CurrencyConverter", false).await.unwrap();
    let first = server.requests();
    assert_eq!(first[0].method, "GET");
    assert_eq!(first[0].path, "/currency.wsdl");
    assert_eq!(other_server.requests().len(), 0);

    w.fx.select(w.other).await;
    let services = w.operations("CurrencyConverter", false).await.unwrap();
    assert_currency_services(&services, &other_server.base());
    assert_eq!(sorted(gets(&other_server)), THREE);
    assert_eq!(server.requests().len(), 3);
}

#[tokio::test]
async fn ac20_e_basic_auth_of_the_request_goes_with_every_get() {
    let server = soap::spawn(SoapOptions {
        basic: Some(("u", "p")),
        ..SoapOptions::default()
    });
    let mut with = soap_request("CurrencyConverter", "{{soapBase}}/currency.wsdl");
    with.auth = basic("u", "p");
    let mut without = soap_request("No auth", "{{soapBase}}/currency.wsdl");
    without.auth = Auth::None;
    let w = open_ws(&server.base(), vec![with, without]).await;

    w.operations("CurrencyConverter", false).await.unwrap();
    let requests = server.requests();
    assert_eq!(requests.len(), 3, "{requests:?}");
    let expected = format!("Basic {}", b64(b"u:p"));
    for r in &requests {
        let auth = (r.headers.iter()).find(|(k, _)| k == "authorization");
        assert_eq!(auth.map(|(_, v)| v.as_str()), Some(&*expected), "{r:?}");
    }

    let e = w.operations("No auth", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_fetch_failed");
    assert_eq!(arg(&e, "status"), "401");
}

#[tokio::test]
async fn ac20_f_proxy_of_the_request_carries_the_wsdl_get() {
    let server = soap::spawn(SoapOptions::default());
    let px = proxy(None);
    let mut r = soap_request("CurrencyConverter", "{{soapBase}}/currency.wsdl");
    r.settings.proxy = Some(px.url.clone());
    let w = open_ws(&server.base(), vec![r]).await;
    w.operations("CurrencyConverter", false).await.unwrap();
    let log = px.log();
    assert!(
        (log.iter()).any(|h| h.method == "GET" && h.target.ends_with("/currency.wsdl")),
        "{log:?}"
    );
}

/// The user's PAC file picks the proxy of the WSDL GETs.
#[tokio::test]
async fn ac20_f_pac_proxy_carries_the_wsdl_get() {
    let server = soap::spawn(SoapOptions::default());
    let px = proxy(None);
    let dir = tempfile::tempdir().unwrap();
    let pac = dir.path().join("proxy.pac");
    let script = format!(
        "function FindProxyForURL(u,h){{return \"PROXY 127.0.0.1:{}\";}}",
        px.port
    );
    std::fs::write(&pac, script).unwrap();
    let network = NetworkSettings {
        proxy_mode: ProxyMode::Pac,
        pac_url: Some(format!("file://{}", pac.display())),
        ..Default::default()
    };
    let w = open_ws_with(
        &server.base(),
        &server.base(),
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
        Some(network),
        vec![],
    )
    .await;
    w.operations("CurrencyConverter", false).await.unwrap();
    let log = px.log();
    assert!(
        (log.iter()).any(|h| h.method == "GET" && h.target.ends_with("/currency.wsdl")),
        "{log:?}"
    );
}

/// The user's extra CA and client certificate apply to the WSDL GETs: the TLS server
/// (trusted only through the CA) sees a client certificate and answers 404.
#[tokio::test]
async fn ac20_f_extra_ca_and_client_cert_apply_to_the_wsdl_get() {
    let (server_ca, client_ca) = (ca("Server CA"), ca("Client CA"));
    let srv = tls_server_reply(&server_ca, Some(&client_ca), Reply::new(404, "")).await;
    let dir = tempfile::tempdir().unwrap();
    let client = leaf(&client_ca, &["client-a"], true);
    let write = |name: &str, text: &str| {
        let p = dir.path().join(name);
        std::fs::write(&p, text).unwrap();
        p.display().to_string()
    };
    let network = NetworkSettings {
        proxy_mode: ProxyMode::Off,
        ca_cert_paths: vec![write("server-ca.pem", &server_ca.pem)],
        client_certs: vec![HostClientCert {
            host: "localhost".into(),
            cert_path: write("client.crt", &client.cert_pem),
            key_path: Some(write("client.key", &client.key_pem)),
            extra: Default::default(),
        }],
        ..Default::default()
    };
    let base = format!("https://localhost:{}", srv.port);
    let w = open_ws_with(
        &base,
        &base,
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
        Some(network),
        vec![],
    )
    .await;
    let e = w.operations("CurrencyConverter", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_fetch_failed");
    assert_eq!(arg(&e, "location"), format!("{base}/currency.wsdl"));
    assert_eq!(arg(&e, "status"), "404");
    assert_eq!(srv.presented(), [true]);
}

#[tokio::test]
async fn ac20_g_workspace_file_without_http_and_path_outside_the_root() {
    let server = soap::spawn(SoapOptions::default());
    let w = open_ws(
        &server.base(),
        vec![
            soap_request("CurrencyConverter file", "wsdl/currency.wsdl"),
            soap_request("Outside", "../outside.wsdl"),
        ],
    )
    .await;
    let services = w.operations("CurrencyConverter file", false).await.unwrap();
    assert_currency_services(&services, &server.base());
    assert_eq!(server.requests().len(), 0, "{:?}", server.requests());

    let e = w.operations("Outside", false).await.unwrap_err();
    assert_eq!(e.code(), "workspace.path_outside");
}

#[tokio::test]
async fn ac20_h_missing_document_and_empty_location() {
    let server = soap::spawn(SoapOptions::default());
    let base = server.base();
    let w = open_ws(
        &base,
        vec![
            soap_request("Missing", "{{soapBase}}/missing.wsdl"),
            soap_request("Empty", ""),
        ],
    )
    .await;
    let e = w.operations("Missing", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_fetch_failed");
    assert_eq!(arg(&e, "location"), format!("{base}/missing.wsdl"));
    assert_eq!(arg(&e, "status"), "404");

    let e = w.operations("Empty", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_missing");
}

#[tokio::test]
async fn ac20_i_envelope_is_the_skeleton_of_the_operation() {
    let server = soap::spawn(SoapOptions::default());
    let base = server.base();
    let w = open_ws(
        &base,
        vec![soap_request(
            "CurrencyConverter",
            "{{soapBase}}/currency.wsdl",
        )],
    )
    .await;
    let got = (w.fx.engine)
        .soap_envelope(
            w.id("CurrencyConverter"),
            &SendContext::default(),
            "CurrencyConverter",
            "CurrencyConverterSoap",
            "ConvertCurrency",
        )
        .await
        .unwrap();

    let root = Location::Url(format!("{base}/currency.wsdl").parse().unwrap());
    let mut loader = Loader::new(root);
    while let Some(at) = loader.pending().into_iter().next() {
        let text = match at.to_string().rsplit('/').next().unwrap() {
            "currency.wsdl" => CURRENCY_WSDL,
            "types.xsd" => TYPES_XSD,
            "common.xsd" => COMMON_XSD,
            other => panic!("unexpected document {other}"),
        };
        let text = text.replace("{{address}}", &base);
        loader.add(&at, text.as_bytes()).unwrap();
    }
    let wsdl = loader.finish().unwrap();
    let expected = envelope::skeleton(
        &wsdl,
        "CurrencyConverter",
        "CurrencyConverterSoap",
        "ConvertCurrency",
    )
    .unwrap();
    assert_eq!(got, expected);
}

/// The fixture SOAP server serves its imports relative to itself, so A is a recording
/// server serving the sample WSDL with its `wsdl:import` pointed at `types.xsd` on the
/// fixture B, which requires Basic `u`/`p`. The request's URL and WSDL are on A. B
/// answers the GET without `authorization` with 401, a non-2xx status, so the load
/// stops there with `soap.wsdl_fetch_failed` (AC-20.e) and B sees exactly one GET.
#[tokio::test]
async fn ac20_k_import_on_another_origin_gets_no_authorization() {
    let b = soap::spawn(SoapOptions {
        basic: Some(("u", "p")),
        ..SoapOptions::default()
    });
    let types_on_b = format!("location=\"{}/types.xsd\"", b.base());
    let a = serve_async(move |hit| match hit.path() {
        "/currency.wsdl" => Reply::new(
            200,
            CURRENCY_WSDL.replace("location=\"types.xsd\"", &types_on_b),
        )
        .header("Content-Type", "text/xml; charset=utf-8"),
        _ => Reply::new(404, ""),
    })
    .await;
    let mut r = soap_request("CurrencyConverter", "{{soapBase}}/currency.wsdl");
    r.auth = basic("u", "p");
    let w = open_ws(&a.base, vec![r]).await;

    let e = w.operations("CurrencyConverter", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_fetch_failed");
    assert_eq!(arg(&e, "status"), "401");

    let expected = format!("Basic {}", b64(b"u:p"));
    let on_a = a.hits();
    assert_eq!(on_a.len(), 1, "{on_a:?}");
    assert_eq!(on_a[0].path(), "/currency.wsdl");
    assert_eq!(on_a[0].header("authorization"), Some(expected));

    let on_b = b.requests();
    assert_eq!(on_b.len(), 1, "{on_b:?}");
    assert_eq!(on_b[0].path, "/types.xsd");
    assert!(
        !(on_b[0].headers.iter()).any(|(k, _)| k == "authorization"),
        "{:?}",
        on_b[0]
    );
}

/// Header rows the request carries as written or inherits (a collection-level
/// `Authorization`, a typed `Cookie`) stay on the request's origins, like the auth.
#[tokio::test]
async fn ac20_k_typed_and_inherited_credentials_stay_off_another_origin() {
    let b = serve_async(|_| Reply::new(404, "")).await;
    let types_on_b = format!("location=\"{}/types.xsd\"", b.base);
    let a = serve_async(move |hit| match hit.path() {
        "/currency.wsdl" => Reply::new(
            200,
            CURRENCY_WSDL.replace("location=\"types.xsd\"", &types_on_b),
        )
        .header("Content-Type", "text/xml; charset=utf-8"),
        _ => Reply::new(404, ""),
    })
    .await;
    let mut r = soap_request("CurrencyConverter", "{{soapBase}}/currency.wsdl");
    r.headers = vec![KeyValue::new("Cookie", "sid=typed")];
    let collection_auth = vec![KeyValue::new("Authorization", "Bearer team-token")];
    let w = open_ws_with(&a.base, &a.base, vec![r], None, collection_auth).await;

    let e = w.operations("CurrencyConverter", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_fetch_failed");
    assert_eq!(arg(&e, "status"), "404");

    let on_a = a.hits();
    assert_eq!(on_a.len(), 1, "{on_a:?}");
    assert_eq!(
        on_a[0].header("authorization").as_deref(),
        Some("Bearer team-token")
    );
    assert_eq!(on_a[0].header("cookie").as_deref(), Some("sid=typed"));

    let on_b = b.hits();
    assert_eq!(on_b.len(), 1, "{on_b:?}");
    assert_eq!(on_b[0].path(), "/types.xsd");
    for name in ["authorization", "cookie"] {
        assert_eq!(on_b[0].header(name), None, "{name} on {:?}", on_b[0]);
    }
}

/// The location a loader error names hides the user info and sensitive query values of
/// the WSDL URL, like the URL of a console entry.
#[tokio::test]
async fn wsdl_error_location_hides_user_info_and_query_secrets() {
    let server = soap::spawn(SoapOptions::default());
    let base = server.base();
    let wsdl = base.replacen("://", "://u:pw-s3cret@", 1) + "/missing.wsdl?token=tk-s3cret";
    let w = open_ws(&base, vec![soap_request("Missing", &wsdl)]).await;

    let e = w.operations("Missing", false).await.unwrap_err();
    assert_eq!(e.code(), "soap.wsdl_fetch_failed");
    let location = arg(&e, "location");
    assert!(!location.contains("s3cret"), "{location}");
    assert!(location.contains("/missing.wsdl"), "{location}");
}

/// `soap.wsdl_too_large` names documents for the document limit and bytes for the size
/// limit.
#[test]
fn wsdl_too_large_text_names_its_unit() {
    let text = |lang: &str, bytes: u64, max: u64| {
        let e = EngineError::from(SoapError::WsdlTooLarge { bytes, max });
        Translator::new(lang).error(e.code(), &e.args())
    };
    let docs = text("en", 33, 32);
    assert!(docs.contains("33 documents"), "{docs}");
    let size = text("en", 9_437_184, 8_388_608);
    assert!(
        size.contains("9437184 bytes") && size.contains("8388608 bytes"),
        "{size}"
    );
    assert!(text("vi", 33, 32).contains("33 tài liệu"));
    assert!(text("vi", 9_437_184, 8_388_608).contains("9437184 byte"));
}
