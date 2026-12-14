//! AC-17.a–j: `sendrook_soap::wsdl` (step-wise loader, services, limits, errors).
//! AC-18.a–g: `sendrook_soap::envelope::skeleton` of the sample WSDL.

use sendrook_model::{SoapStyle, SoapVersion};
use sendrook_soap::envelope::skeleton;
use sendrook_soap::error::SoapError;
use sendrook_soap::fixture::{CURRENCY_WSDL, WSDL2_SAMPLE};
use sendrook_soap::wsdl::{self, Loader, Location, WSDL_MAX_BYTES, WSDL_MAX_DOCS, Wsdl};
use url::Url;

use super::support::*;

const BASE: &str = "http://example.test/svc";

fn at(name: &str) -> Location {
    Location::Url(Url::parse(&format!("{BASE}/{name}")).unwrap())
}

/// The last path segment of a location.
fn name_of(l: &Location) -> String {
    match l {
        Location::Url(u) => u.path().rsplit('/').next().unwrap().to_string(),
        Location::File(f) => f.rsplit('/').next().unwrap().to_string(),
    }
}

/// Runs the loader from `root`, answering each pending location with `doc(name)`;
/// the first error of `add` or `finish`.
fn load(root: Location, doc: impl Fn(&str) -> String) -> Result<Wsdl, SoapError> {
    let mut loader = Loader::new(root);
    let mut steps = 0;
    while let Some(next) = loader.pending().into_iter().next() {
        steps += 1;
        assert!(steps < 100, "loader never finishes");
        loader.add(&next, doc(&name_of(&next)).as_bytes())?;
    }
    loader.finish()
}

fn sample(name: &str) -> String {
    wsdl_docs(BASE)
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no document {name}"))
        .1
}

fn soap_err<T>(r: Result<T, SoapError>) -> (String, std::collections::BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => (e.code().to_string(), e.args()),
    }
}

#[test]
fn ac17_a_loader_asks_for_each_import_in_turn() {
    let mut loader = Loader::new(at("currency.wsdl"));
    assert_eq!(loader.pending(), [at("currency.wsdl")]);
    loader
        .add(&at("currency.wsdl"), sample("currency.wsdl").as_bytes())
        .unwrap();
    assert_eq!(loader.pending(), [at("types.xsd")]);
    loader
        .add(&at("types.xsd"), sample("types.xsd").as_bytes())
        .unwrap();
    assert_eq!(loader.pending(), [at("common.xsd")]);
    loader
        .add(&at("common.xsd"), sample("common.xsd").as_bytes())
        .unwrap();
    assert!(loader.pending().is_empty());
    loader.finish().unwrap();
}

#[test]
fn ac17_b_one_service_two_soap_ports() {
    let services = sample_wsdl(BASE).services();
    assert_eq!(services.services.len(), 1);
    let s = &services.services[0];
    assert_eq!(s.name, "CurrencyConverter");
    let ports: Vec<(&str, SoapVersion)> = s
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
    assert_eq!(s.ports[0].address, format!("{BASE}/currency.asmx"));
}

#[test]
fn ac17_c_operations_action_style_input() {
    let services = sample_wsdl(BASE).services();
    for port in &services.services[0].ports {
        let convert = port
            .operations
            .iter()
            .find(|o| o.name == "ConvertCurrency")
            .expect("ConvertCurrency");
        assert_eq!(convert.action, ACTION);
        assert_eq!(convert.style, SoapStyle::Document);
        assert_eq!(
            convert.input,
            "{http://example.test/currency}ConvertCurrency"
        );
        let list = port
            .operations
            .iter()
            .find(|o| o.name == "ListCurrencies")
            .expect("ListCurrencies");
        assert_eq!(list.action, "");
        assert_eq!(list.style, SoapStyle::Rpc);
    }
}

#[test]
fn ac17_d_file_location_imports_stay_in_the_folder() {
    let mut loader = Loader::new(Location::File("wsdl/currency.wsdl".into()));
    let root = Location::File("wsdl/currency.wsdl".into());
    loader
        .add(&root, sample("currency.wsdl").as_bytes())
        .unwrap();
    assert_eq!(loader.pending(), [Location::File("wsdl/types.xsd".into())]);
    loader
        .add(
            &Location::File("wsdl/types.xsd".into()),
            sample("types.xsd").as_bytes(),
        )
        .unwrap();
    assert_eq!(loader.pending(), [Location::File("wsdl/common.xsd".into())]);
}

#[test]
fn ac17_e_import_cycle_loads_each_document_once() {
    // common.xsd imports types.xsd back.
    let cyclic = sample("common.xsd").replace(
        "elementFormDefault=\"qualified\">",
        "elementFormDefault=\"qualified\">\n  <xsd:import namespace=\"http://example.test/currency\" schemaLocation=\"types.xsd\"/>",
    );
    let asked = std::cell::RefCell::new(Vec::new());
    let wsdl = load(at("currency.wsdl"), |name| {
        asked.borrow_mut().push(name.to_string());
        if name == "common.xsd" {
            cyclic.clone()
        } else {
            sample(name)
        }
    })
    .unwrap();
    assert_eq!(
        *asked.borrow(),
        ["currency.wsdl", "types.xsd", "common.xsd"]
    );
    assert_eq!(wsdl.services().services.len(), 1);
}

#[test]
fn ac17_f_parse_without_imports_lists_two_ports() {
    let wsdl = wsdl::parse(
        CURRENCY_WSDL.replace("{{address}}", BASE).as_bytes(),
        at("currency.wsdl"),
    )
    .unwrap();
    assert_eq!(wsdl.services().services[0].ports.len(), 2);
}

#[test]
fn ac17_g_wsdl2_is_unsupported() {
    let (code, args) = soap_err(wsdl::parse(WSDL2_SAMPLE.as_bytes(), at("v2.wsdl")));
    assert_eq!(code, "soap.wsdl_unsupported");
    assert_eq!(arg(&args, "feature"), Some("wsdl2"));
}

#[test]
fn ac17_h_broken_documents_are_wsdl_invalid() {
    let broken =
        "<?xml version=\"1.0\"?>\n<definitions xmlns=\"http://schemas.xmlsoap.org/wsdl/\">\n";
    let (code, args) = soap_err(wsdl::parse(broken.as_bytes(), at("bad.wsdl")));
    assert_eq!(code, "soap.wsdl_invalid");
    for key in ["location", "line", "column", "message"] {
        assert!(args.contains_key(key), "{key}: {args:?}");
    }

    let mut utf16 = vec![0xff, 0xfe];
    for u in "<definitions/>".encode_utf16() {
        utf16.extend(u.to_le_bytes());
    }
    let (code, _) = soap_err(wsdl::parse(&utf16, at("utf16.wsdl")));
    assert_eq!(code, "soap.wsdl_invalid");

    let missing = sample("currency.wsdl")
        .replace("element=\"tns:ConvertCurrency\"", "element=\"tns:Missing\"");
    assert!(wsdl::parse(missing.as_bytes(), at("currency.wsdl")).is_ok());
    let (code, _) = soap_err(load(at("currency.wsdl"), |name| {
        if name == "currency.wsdl" {
            missing.clone()
        } else {
            sample(name)
        }
    }));
    assert_eq!(code, "soap.wsdl_invalid");
}

/// `text` without the `<wsdl:port name="<name>" …</wsdl:port>` element.
fn drop_port(text: &str, name: &str) -> String {
    let start = text
        .find(&format!("<wsdl:port name=\"{name}\""))
        .unwrap_or_else(|| panic!("no port {name}"));
    let end = start + text[start..].find("</wsdl:port>").unwrap() + "</wsdl:port>".len();
    format!("{}{}", &text[..start], &text[end..])
}

#[test]
fn ac17_i_http_binding_only_has_no_soap_port() {
    let http_only = drop_port(
        &drop_port(&sample("currency.wsdl"), "CurrencyConverterSoap12"),
        "CurrencyConverterSoap",
    );
    let (code, _) = soap_err(load(at("currency.wsdl"), |name| {
        if name == "currency.wsdl" {
            http_only.clone()
        } else {
            sample(name)
        }
    }));
    assert_eq!(code, "soap.no_soap_port");
}

#[test]
fn ac17_j_document_count_and_size_limits() {
    assert_eq!(WSDL_MAX_DOCS, 32);
    assert_eq!(WSDL_MAX_BYTES, 8 * 1024 * 1024);
    let root = sample("currency.wsdl").replace("location=\"types.xsd\"", "location=\"x1.xsd\"");
    let (code, args) = soap_err(load(at("currency.wsdl"), |name| {
        if name == "currency.wsdl" {
            return root.clone();
        }
        let n: usize = name
            .trim_start_matches('x')
            .trim_end_matches(".xsd")
            .parse()
            .unwrap();
        format!(
            "<?xml version=\"1.0\"?>\n<xsd:schema xmlns:xsd=\"http://www.w3.org/2001/XMLSchema\" targetNamespace=\"{TNS}\">\n  <xsd:import namespace=\"{TNS}\" schemaLocation=\"x{}.xsd\"/>\n</xsd:schema>\n",
            n + 1
        )
    }));
    assert_eq!(code, "soap.wsdl_too_large");
    assert_eq!(arg(&args, "bytes"), Some("33"));
    assert_eq!(arg(&args, "max"), Some("32"));

    let mut big = sample("currency.wsdl");
    big.push_str("<!--");
    big.push_str(&"a".repeat(WSDL_MAX_BYTES));
    big.push_str("-->\n");
    let (code, args) = soap_err(wsdl::parse(big.as_bytes(), at("currency.wsdl")));
    assert_eq!(code, "soap.wsdl_too_large");
    assert_eq!(arg(&args, "max"), Some("8388608"));
    assert_eq!(arg(&args, "bytes"), Some(big.len().to_string().as_str()));
}

// ---------------------------------------------------------------- envelope

/// Element names in document order, checking that every start tag is closed in order.
fn well_formed(xml: &str) -> bool {
    let mut stack: Vec<String> = vec![];
    let mut rest = xml;
    while let Some(i) = rest.find('<') {
        rest = &rest[i..];
        if rest.starts_with("<?") {
            rest = &rest[rest.find("?>").map(|e| e + 2).unwrap_or(rest.len())..];
            continue;
        }
        if rest.starts_with("<!--") {
            let Some(e) = rest.find("-->") else {
                return false;
            };
            rest = &rest[e + 3..];
            continue;
        }
        let Some(e) = rest.find('>') else {
            return false;
        };
        let tag = &rest[1..e];
        rest = &rest[e + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            if stack.pop().as_deref() != Some(name.trim()) {
                return false;
            }
        } else if !tag.ends_with('/') {
            stack.push(tag.split_whitespace().next().unwrap_or("").to_string());
        }
    }
    stack.is_empty()
}

fn envelope_of(port: &str, operation: &str) -> String {
    skeleton(&sample_wsdl(BASE), "CurrencyConverter", port, operation).unwrap()
}

fn convert() -> String {
    envelope_of("CurrencyConverterSoap", "ConvertCurrency")
}

#[test]
fn ac18_a_valid_indented_soap11_envelope() {
    let xml = convert();
    assert!(well_formed(&xml), "{xml}");
    for line in xml.lines() {
        let indent = line.len() - line.trim_start_matches(' ').len();
        assert_eq!(indent % 2, 0, "{line:?}");
        assert!(!line.starts_with('\t'), "{line:?}");
    }
    let root = xml
        .lines()
        .find(|l| l.trim_start().starts_with("<soap:Envelope"))
        .unwrap_or_else(|| panic!("no root: {xml}"));
    assert!(
        root.contains(&format!("xmlns:soap=\"{SOAP11_NS}\"")),
        "{root}"
    );
    assert!(root.contains(&format!("xmlns:tns=\"{TNS}\"")), "{root}");
    assert!(!xml.contains("soap:Header"), "{xml}");
    assert!(xml.contains("<soap:Body>"), "{xml}");
}

#[test]
fn ac18_b_scalar_defaults() {
    let xml = convert();
    for part in [
        "<tns:ConvertCurrency>",
        "<tns:From></tns:From>",
        "<tns:To></tns:To>",
        "<tns:Amount>0</tns:Amount>",
        "<tns:Mode>half_up</tns:Mode>",
    ] {
        assert!(xml.contains(part), "{part}: {xml}");
    }
}

#[test]
fn ac18_c_optional_comment_before_note() {
    let xml = convert();
    let lines: Vec<&str> = xml.lines().map(str::trim).collect();
    let note = lines
        .iter()
        .position(|l| l.starts_with("<tns:Note>"))
        .unwrap_or_else(|| panic!("no Note: {xml}"));
    assert_eq!(lines[note - 1], "<!-- optional -->");
}

#[test]
fn ac18_d_nested_rate_stops_at_depth_three() {
    let xml = convert();
    let rate = &xml[xml.find("<tns:Rate>").expect("Rate")..xml.find("</tns:Rate>").expect("/Rate")];
    assert!(rate.contains("<tns:Live>false</tns:Live>"), "{rate}");
    assert!(
        rate.contains("<tns:At>1970-01-01T00:00:00Z</tns:At>"),
        "{rate}"
    );
    let parent = rate.find("<tns:Parent>").expect("Parent");
    let empty = rate.find("<tns:Parent/>").expect("empty Parent");
    assert!(parent < empty);
    assert_eq!(xml.matches("<tns:Parent/>").count(), 1);
    assert_eq!(xml.matches("<tns:Parent>").count(), 1, "{xml}");
}

#[test]
fn ac18_e_soap12_port_uses_the_12_namespace() {
    let xml = envelope_of("CurrencyConverterSoap12", "ConvertCurrency");
    assert!(
        xml.contains(&format!("xmlns:soap=\"{SOAP12_NS}\"")),
        "{xml}"
    );
    assert!(!xml.contains(SOAP11_NS), "{xml}");
}

#[test]
fn ac18_f_rpc_wrapper_with_unprefixed_parts() {
    let xml = envelope_of("CurrencyConverterSoap", "ListCurrencies");
    assert!(
        xml.contains("<rpc:ListCurrencies xmlns:rpc=\"http://example.test/currency/rpc\">"),
        "{xml}"
    );
    assert!(xml.contains("<region></region>"), "{xml}");
    assert_eq!(xml.matches("<codes></codes>").count(), 1, "{xml}");
}

#[test]
fn ac18_g_unknown_operation_port_or_service() {
    let wsdl = sample_wsdl(BASE);
    for (service, port, op) in [
        ("CurrencyConverter", "CurrencyConverterSoap", "Nope"),
        ("CurrencyConverter", "NopePort", "ConvertCurrency"),
        ("NopeService", "CurrencyConverterSoap", "ConvertCurrency"),
    ] {
        let (code, args) = soap_err(skeleton(&wsdl, service, port, op));
        assert_eq!(code, "soap.operation_not_found");
        assert_eq!(
            arg(&args, "operation"),
            Some(format!("{service}/{port}/{op}").as_str())
        );
    }
}
