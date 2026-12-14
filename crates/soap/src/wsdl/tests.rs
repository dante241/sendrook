#![cfg(feature = "fixture")]

use std::collections::{HashMap, HashSet};

use sendrook_model::{SoapStyle, SoapVersion};
use url::Url;

use super::{Loader, Location, WSDL_MAX_BYTES, WSDL_MAX_DOCS, Wsdl, parse};
use crate::error::SoapError;
use crate::fixture::{COMMON_XSD, CURRENCY_WSDL, TYPES_XSD, WSDL2_SAMPLE};

const BASE: &str = "http://127.0.0.1:8099";

fn url(path: &str) -> Location {
    Location::Url(Url::parse(&format!("{BASE}/{path}")).unwrap())
}

fn currency_wsdl() -> String {
    CURRENCY_WSDL.replace("{{address}}", BASE)
}

/// Drives a loader over `docs` (location → content) until nothing is pending;
/// returns the loader and every `pending()` seen, in order.
fn drive(root: Location, docs: &HashMap<Location, String>) -> (Loader, Vec<Vec<Location>>) {
    let mut loader = Loader::new(root);
    let mut seen = Vec::new();
    loop {
        let pending = loader.pending();
        seen.push(pending.clone());
        let Some(next) = pending.first() else {
            return (loader, seen);
        };
        loader.add(next, docs[next].as_bytes()).unwrap();
    }
}

fn currency_docs(at: impl Fn(&str) -> Location) -> HashMap<Location, String> {
    HashMap::from([
        (at("currency.wsdl"), currency_wsdl()),
        (at("types.xsd"), TYPES_XSD.to_owned()),
        (at("common.xsd"), COMMON_XSD.to_owned()),
    ])
}

fn loaded() -> Wsdl {
    let (loader, _) = drive(url("currency.wsdl"), &currency_docs(url));
    loader.finish().unwrap()
}

fn args(err: &SoapError) -> HashMap<String, String> {
    err.args().into_iter().collect()
}

#[test]
fn ac17_a_loader_url_pending_goes_wsdl_types_common_then_empty() {
    let (loader, seen) = drive(url("currency.wsdl"), &currency_docs(url));
    assert_eq!(
        seen,
        vec![
            vec![url("currency.wsdl")],
            vec![url("types.xsd")],
            vec![url("common.xsd")],
            vec![],
        ]
    );
    assert!(loader.finish().is_ok());
}

#[test]
fn ac17_b_services_one_service_soap11_and_soap12_ports_without_http() {
    let services = loaded().services();
    assert_eq!(services.services.len(), 1);
    let service = &services.services[0];
    assert_eq!(service.name, "CurrencyConverter");
    let ports: Vec<(&str, SoapVersion)> = service
        .ports
        .iter()
        .map(|p| (p.name.as_str(), p.version))
        .collect();
    assert_eq!(
        ports,
        vec![
            ("CurrencyConverterSoap", SoapVersion::Soap11),
            ("CurrencyConverterSoap12", SoapVersion::Soap12),
        ]
    );
    assert_eq!(service.ports[0].address, format!("{BASE}/currency.asmx"));
    assert!(
        service
            .ports
            .iter()
            .all(|p| p.name != "CurrencyConverterHttpGet")
    );
}

#[test]
fn ac17_c_operations_carry_action_style_and_input() {
    let services = loaded().services();
    for port in &services.services[0].ports {
        let convert = port
            .operations
            .iter()
            .find(|o| o.name == "ConvertCurrency")
            .unwrap_or_else(|| panic!("ConvertCurrency missing on {}", port.name));
        assert_eq!(
            convert.action,
            "http://example.test/currency/ConvertCurrency"
        );
        assert_eq!(convert.style, SoapStyle::Document);
        assert_eq!(
            convert.input,
            "{http://example.test/currency}ConvertCurrency"
        );
        let list = port
            .operations
            .iter()
            .find(|o| o.name == "ListCurrencies")
            .unwrap_or_else(|| panic!("ListCurrencies missing on {}", port.name));
        assert_eq!(list.action, "");
        assert_eq!(list.style, SoapStyle::Rpc);
    }
}

#[test]
fn ac17_d_file_location_imports_resolve_relative_to_the_file() {
    let file = |name: &str| Location::File(format!("wsdl/{name}"));
    let (loader, seen) = drive(file("currency.wsdl"), &currency_docs(file));
    assert_eq!(seen[1], vec![file("types.xsd")]);
    assert_eq!(seen[2], vec![file("common.xsd")]);
    assert!(loader.finish().is_ok());
}

#[test]
fn ac17_e_import_cycle_loads_each_location_once() {
    // common.xsd imports types.xsd back: types → common → types.
    let common = COMMON_XSD.replace(
        "elementFormDefault=\"qualified\">",
        "elementFormDefault=\"qualified\">\n  <xsd:import namespace=\"http://example.test/currency\" schemaLocation=\"types.xsd\"/>",
    );
    assert_ne!(common, COMMON_XSD, "the cycle import was not inserted");
    let mut docs = currency_docs(url);
    docs.insert(url("common.xsd"), common);
    let (loader, seen) = drive(url("currency.wsdl"), &docs);
    let requested: Vec<&Location> = seen.iter().filter_map(|p| p.first()).collect();
    assert_eq!(requested.len(), 3);
    assert_eq!(
        requested.iter().collect::<HashSet<_>>().len(),
        3,
        "a location was requested twice: {requested:?}"
    );
    assert!(loader.finish().is_ok());
}

#[test]
fn ac17_f_parse_without_imports_gives_two_ports() {
    let wsdl = parse(currency_wsdl().as_bytes(), url("currency.wsdl")).unwrap();
    let services = wsdl.services();
    assert_eq!(services.services.len(), 1);
    assert_eq!(services.services[0].ports.len(), 2);
}

#[test]
fn ac17_g_wsdl2_is_unsupported() {
    let err = parse(WSDL2_SAMPLE.as_bytes(), url("v2.wsdl")).unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_unsupported");
    assert_eq!(args(&err)["feature"], "wsdl2");
}

#[test]
fn ac17_h_unclosed_definitions_is_invalid_with_position() {
    let open = currency_wsdl().replace("</wsdl:definitions>", "");
    let err = parse(open.as_bytes(), url("currency.wsdl")).unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_invalid");
    let args = args(&err);
    for key in ["location", "line", "column", "message"] {
        assert!(args.contains_key(key), "missing arg {key}: {args:?}");
    }
}

#[test]
fn ac17_h_utf16_bom_is_invalid() {
    let mut bytes = vec![0xFF, 0xFE];
    for unit in currency_wsdl().encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let err = parse(&bytes, url("currency.wsdl")).unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_invalid");
}

#[test]
fn ac17_h_missing_element_is_invalid_at_finish_not_at_parse() {
    let wsdl =
        currency_wsdl().replace("element=\"tns:ConvertCurrency\"", "element=\"tns:Missing\"");
    assert!(parse(wsdl.as_bytes(), url("currency.wsdl")).is_ok());
    let mut docs = currency_docs(url);
    docs.insert(url("currency.wsdl"), wsdl);
    let (loader, _) = drive(url("currency.wsdl"), &docs);
    let err = loader.finish().unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_invalid");
}

#[test]
fn ac17_i_http_only_binding_has_no_soap_port() {
    let wsdl = r#"<?xml version="1.0" encoding="utf-8"?>
<wsdl:definitions xmlns:wsdl="http://schemas.xmlsoap.org/wsdl/"
                  xmlns:http="http://schemas.xmlsoap.org/wsdl/http/"
                  xmlns:tns="http://example.test/currency"
                  targetNamespace="http://example.test/currency">
  <wsdl:portType name="PT">
    <wsdl:operation name="Ping"/>
  </wsdl:portType>
  <wsdl:binding name="HttpGet" type="tns:PT">
    <http:binding verb="GET"/>
    <wsdl:operation name="Ping">
      <http:operation location="/Ping"/>
    </wsdl:operation>
  </wsdl:binding>
  <wsdl:service name="S">
    <wsdl:port name="P" binding="tns:HttpGet">
      <http:address location="http://example.test/"/>
    </wsdl:port>
  </wsdl:service>
</wsdl:definitions>"#;
    let err = parse(wsdl.as_bytes(), url("http.wsdl")).unwrap_err();
    assert_eq!(err.code(), "soap.no_soap_port");
}

#[test]
fn ac17_j_document_33_is_too_large() {
    assert_eq!(WSDL_MAX_DOCS, 32);
    // A chain of schemas, each importing the next one.
    let schema = |i: usize| {
        format!(
            r#"<xsd:schema xmlns:xsd="http://www.w3.org/2001/XMLSchema" targetNamespace="urn:d{i}"><xsd:import namespace="urn:d{next}" schemaLocation="d{next}.xsd"/></xsd:schema>"#,
            next = i + 1
        )
    };
    let mut loader = Loader::new(url("d0.xsd"));
    for i in 0..WSDL_MAX_DOCS {
        loader
            .add(&url(&format!("d{i}.xsd")), schema(i).as_bytes())
            .unwrap();
    }
    let at = url(&format!("d{WSDL_MAX_DOCS}.xsd"));
    assert_eq!(loader.pending(), vec![at.clone()]);
    let err = loader
        .add(&at, schema(WSDL_MAX_DOCS).as_bytes())
        .unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_too_large");
    let args = args(&err);
    assert_eq!(args["bytes"], "33");
    assert_eq!(args["max"], "32");
}

#[test]
fn ac17_j_document_above_8_mib_is_too_large() {
    assert_eq!(WSDL_MAX_BYTES, 8 * 1024 * 1024);
    let mut big = currency_wsdl().into_bytes();
    big.resize(WSDL_MAX_BYTES + 1, b' ');
    let mut loader = Loader::new(url("currency.wsdl"));
    let err = loader.add(&url("currency.wsdl"), &big).unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_too_large");
    let args = args(&err);
    assert_eq!(args["bytes"], (WSDL_MAX_BYTES + 1).to_string());
    assert_eq!(args["max"], "8388608");
}

#[test]
fn location_and_wsdl_derive_the_contract_traits() {
    fn traits<T: std::fmt::Debug + Clone + PartialEq + Eq + std::hash::Hash>() {}
    traits::<Location>();
    assert!(!format!("{:?}", loaded()).is_empty());
}

/// A schema whose root holds `depth - 1` nested `<a>` elements.
fn nested_schema(depth: usize) -> String {
    format!(
        r#"<xsd:schema xmlns:xsd="http://www.w3.org/2001/XMLSchema">{}{}</xsd:schema>"#,
        "<a>".repeat(depth - 1),
        "</a>".repeat(depth - 1)
    )
}

#[test]
fn document_nested_deeper_than_256_is_wsdl_invalid() {
    let mut loader = Loader::new(url("deep.xsd"));
    let err = loader
        .add(&url("deep.xsd"), nested_schema(10_000).as_bytes())
        .unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_invalid");
    assert!(args(&err)["message"].contains("256"), "{err:?}");

    let mut loader = Loader::new(url("ok.xsd"));
    loader
        .add(&url("ok.xsd"), nested_schema(256).as_bytes())
        .unwrap();
}

#[test]
fn file_root_with_dot_and_empty_segments_loads_once_through_an_import_cycle() {
    // common.xsd imports the root back: currency → types → common → currency.
    let common = COMMON_XSD.replace(
        "elementFormDefault=\"qualified\">",
        "elementFormDefault=\"qualified\">\n  <xsd:import schemaLocation=\"currency.wsdl\"/>",
    );
    assert_ne!(common, COMMON_XSD, "the cycle import was not inserted");
    let file = |name: &str| Location::File(format!("wsdl/{name}"));
    let mut docs = currency_docs(file);
    docs.insert(file("common.xsd"), common);
    let root = Location::File("./wsdl//currency.wsdl".into());
    docs.insert(root.clone(), docs[&file("currency.wsdl")].clone());
    let (loader, seen) = drive(root, &docs);
    let requested: Vec<&Location> = seen.iter().filter_map(|p| p.first()).collect();
    assert_eq!(
        requested,
        [file("currency.wsdl"), file("types.xsd"), file("common.xsd")]
            .iter()
            .collect::<Vec<_>>()
    );
    assert_eq!(loader.finish().unwrap().services().services.len(), 1);
}
