//! Sample WSDL documents for tests. The `{{address}}` placeholder in the port
//! addresses stays as is; a test server replaces it with its own base URL.

/// WSDL 1.1 `CurrencyConverter` service; imports `types.xsd` via `wsdl:import`.
pub const CURRENCY_WSDL: &str = include_str!("fixture/currency/currency.wsdl");

/// Schema with the `ConvertCurrency` element; imports `common.xsd` via `xsd:import`.
pub const TYPES_XSD: &str = include_str!("fixture/currency/types.xsd");

/// Schema with the recursive `RateInfo` type.
pub const COMMON_XSD: &str = include_str!("fixture/currency/common.xsd");

/// A WSDL 2.0 document, which the loader does not support.
pub const WSDL2_SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<description xmlns="http://www.w3.org/ns/wsdl" targetNamespace="http://example.test/currency">
  <interface name="CurrencyConverter"/>
</description>
"#;
