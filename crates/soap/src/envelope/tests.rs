#![cfg(feature = "fixture")]

use quick_xml::events::Event;
use quick_xml::reader::NsReader;
use url::Url;

use super::skeleton;
use crate::fixture::{COMMON_XSD, CURRENCY_WSDL, TYPES_XSD};
use crate::wsdl::{Loader, Location, Wsdl, parse};

const BASE: &str = "http://127.0.0.1:8099";
const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const SOAP12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

fn url(path: &str) -> Location {
    Location::Url(Url::parse(&format!("{BASE}/{path}")).unwrap())
}

fn load(wsdl: &str) -> Wsdl {
    let docs = [
        (url("currency.wsdl"), wsdl.to_owned()),
        (url("types.xsd"), TYPES_XSD.to_owned()),
        (url("common.xsd"), COMMON_XSD.to_owned()),
    ];
    let mut loader = Loader::new(url("currency.wsdl"));
    while let Some(next) = loader.pending().first().cloned() {
        let (_, bytes) = docs.iter().find(|(at, _)| *at == next).unwrap();
        loader.add(&next, bytes.as_bytes()).unwrap();
    }
    loader.finish().unwrap()
}

fn wsdl() -> Wsdl {
    load(&CURRENCY_WSDL.replace("{{address}}", BASE))
}

fn convert(port: &str) -> String {
    skeleton(&wsdl(), "CurrencyConverter", port, "ConvertCurrency").unwrap()
}

/// Every line, with its count of leading spaces.
fn lines(xml: &str) -> Vec<(usize, &str)> {
    xml.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| (l.len() - l.trim_start().len(), l.trim()))
        .collect()
}

fn indent_of(xml: &str, line: &str) -> usize {
    lines(xml)
        .into_iter()
        .find(|(_, l)| *l == line)
        .unwrap_or_else(|| panic!("no line {line} in\n{xml}"))
        .0
}

/// The trimmed lines between the start line `open` and its end line `close`.
fn inside<'a>(xml: &'a str, open: &str, close: &str) -> Vec<&'a str> {
    let all = lines(xml);
    let start = all
        .iter()
        .position(|(_, l)| *l == open)
        .unwrap_or_else(|| panic!("no line {open} in\n{xml}"));
    let level = all[start].0;
    let end = all[start..]
        .iter()
        .position(|(i, l)| *i == level && *l == close)
        .unwrap_or_else(|| panic!("no line {close} in\n{xml}"))
        + start;
    all[start + 1..end].iter().map(|(_, l)| *l).collect()
}

/// The root element's namespace; panics when the XML is not well formed.
fn root_namespace(xml: &str) -> String {
    let mut reader = NsReader::from_str(xml);
    let mut root = None;
    loop {
        match reader.read_resolved_event().expect("well-formed XML") {
            (ns, Event::Start(e)) if root.is_none() => {
                assert_eq!(e.name().as_ref(), "soap:Envelope");
                root = Some(format!("{ns:?}"));
            }
            (_, Event::Eof) => break,
            _ => {}
        }
    }
    root.expect("a root element")
}

#[test]
fn ac18_a_soap11_envelope_is_valid_two_space_indented_without_header() {
    let xml = convert("CurrencyConverterSoap");
    assert!(root_namespace(&xml).contains(SOAP11_NS), "{xml}");
    let root = lines(&xml)
        .into_iter()
        .find(|(_, l)| l.starts_with("<soap:Envelope"))
        .unwrap()
        .1;
    assert!(
        root.contains(&format!("xmlns:soap=\"{SOAP11_NS}\"")),
        "{root}"
    );
    assert!(
        root.contains("xmlns:tns=\"http://example.test/currency\""),
        "{root}"
    );
    assert!(!xml.contains("soap:Header"), "{xml}");
    assert_eq!(
        indent_of(&xml, "<soap:Body>"),
        indent_of(&xml, "</soap:Envelope>") + 2
    );
    assert_eq!(
        indent_of(&xml, "<tns:ConvertCurrency>"),
        indent_of(&xml, "<soap:Body>") + 2
    );
    assert_eq!(
        indent_of(&xml, "<tns:From></tns:From>"),
        indent_of(&xml, "<tns:ConvertCurrency>") + 2
    );
    assert!(lines(&xml).iter().all(|(n, _)| n % 2 == 0), "{xml}");
}

#[test]
fn ac18_b_simple_fields_get_type_defaults() {
    let xml = convert("CurrencyConverterSoap");
    let body = inside(&xml, "<tns:ConvertCurrency>", "</tns:ConvertCurrency>");
    for line in [
        "<tns:From></tns:From>",
        "<tns:To></tns:To>",
        "<tns:Amount>0</tns:Amount>",
        "<tns:Mode>half_up</tns:Mode>",
    ] {
        assert!(body.contains(&line), "no {line} in\n{xml}");
    }
}

#[test]
fn ac18_c_optional_comment_right_before_note() {
    let xml = convert("CurrencyConverterSoap");
    let all = lines(&xml);
    let note = all
        .iter()
        .position(|(_, l)| l.starts_with("<tns:Note>"))
        .unwrap_or_else(|| panic!("no <tns:Note> in\n{xml}"));
    assert_eq!(all[note - 1].1, "<!-- optional -->");
}

#[test]
fn ac18_d_nested_type_stops_empty_at_depth_three() {
    let xml = convert("CurrencyConverterSoap");
    let rate = inside(&xml, "<tns:Rate>", "</tns:Rate>");
    for line in [
        "<tns:Live>false</tns:Live>",
        "<tns:At>1970-01-01T00:00:00Z</tns:At>",
        "<tns:Parent>",
    ] {
        assert!(rate.contains(&line), "no {line} in <tns:Rate> of\n{xml}");
    }
    let parent = inside(&xml, "<tns:Parent>", "</tns:Parent>");
    assert!(parent.contains(&"<tns:Parent/>"), "{xml}");
    assert_eq!(xml.matches("<tns:Parent/>").count(), 1, "{xml}");
    assert_eq!(xml.matches("<tns:Parent>").count(), 1, "{xml}");
}

#[test]
fn ac18_e_soap12_port_uses_the_soap12_namespace() {
    let xml = convert("CurrencyConverterSoap12");
    assert!(root_namespace(&xml).contains(SOAP12_NS), "{xml}");
    assert!(
        xml.contains(&format!("xmlns:soap=\"{SOAP12_NS}\"")),
        "{xml}"
    );
}

#[test]
fn ac18_f_rpc_operation_wraps_unprefixed_parts() {
    let xml = skeleton(
        &wsdl(),
        "CurrencyConverter",
        "CurrencyConverterSoap",
        "ListCurrencies",
    )
    .unwrap();
    root_namespace(&xml);
    let parts = inside(
        &xml,
        "<rpc:ListCurrencies xmlns:rpc=\"http://example.test/currency/rpc\">",
        "</rpc:ListCurrencies>",
    );
    assert!(parts.contains(&"<region></region>"), "{xml}");
    assert_eq!(
        parts.iter().filter(|l| **l == "<codes></codes>").count(),
        1,
        "{xml}"
    );
}

#[test]
fn ac18_g_unknown_operation_port_or_service_is_not_found() {
    let wsdl = wsdl();
    for (service, port, operation) in [
        ("CurrencyConverter", "CurrencyConverterSoap", "Nope"),
        ("CurrencyConverter", "Nope", "ConvertCurrency"),
        ("Nope", "CurrencyConverterSoap", "ConvertCurrency"),
    ] {
        let err = skeleton(&wsdl, service, port, operation).unwrap_err();
        assert_eq!(err.code(), "soap.operation_not_found");
        assert_eq!(
            err.args()["operation"],
            format!("{service}/{port}/{operation}")
        );
    }
}

// Contract: `envelope::skeleton` reports an undeclared element as `soap.wsdl_invalid`.
#[test]
fn skeleton_of_an_undeclared_element_is_wsdl_invalid() {
    let source = CURRENCY_WSDL
        .replace("{{address}}", BASE)
        .replace("element=\"tns:ConvertCurrency\"", "element=\"tns:Missing\"");
    let wsdl = parse(source.as_bytes(), url("currency.wsdl")).unwrap();
    let err = skeleton(
        &wsdl,
        "CurrencyConverter",
        "CurrencyConverterSoap",
        "ConvertCurrency",
    )
    .unwrap_err();
    assert_eq!(err.code(), "soap.wsdl_invalid");
}

#[test]
fn wide_recursive_type_keeps_the_sample_small_and_well_formed() {
    // `RateInfo` with 500 children of type `RateInfo`: about 250 000 lines unbounded.
    let children: String = (0..500)
        .map(|i| format!("<xsd:element name=\"Child{i}\" type=\"tns:RateInfo\"/>"))
        .collect();
    let common = COMMON_XSD.replace(
        "<xsd:element name=\"Source\" type=\"xsd:string\"/>",
        &children,
    );
    assert_ne!(common, COMMON_XSD, "the children were not inserted");
    let docs = [
        (
            url("currency.wsdl"),
            CURRENCY_WSDL.replace("{{address}}", BASE),
        ),
        (url("types.xsd"), TYPES_XSD.to_owned()),
        (url("common.xsd"), common),
    ];
    let mut loader = Loader::new(url("currency.wsdl"));
    while let Some(next) = loader.pending().first().cloned() {
        let (_, text) = docs.iter().find(|(at, _)| *at == next).unwrap();
        loader.add(&next, text.as_bytes()).unwrap();
    }
    let wsdl = loader.finish().unwrap();
    let xml = skeleton(
        &wsdl,
        "CurrencyConverter",
        "CurrencyConverterSoap",
        "ConvertCurrency",
    )
    .unwrap();
    assert!(xml.len() < 2 * 1024 * 1024, "{} bytes", xml.len());
    root_namespace(&xml);
}
