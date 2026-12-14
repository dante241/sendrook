//! WSDL 1.1 documents loaded step by step into a service tree.
//!
//! The loader does no IO: [`Loader::pending`] names the documents still needed
//! (the root, then every `wsdl:import` / `xsd:import` / `xsd:include` target),
//! the caller fetches each one and hands it to [`Loader::add`].

mod dom;
mod xsd;

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use sendrook_model::{
    SoapOperationInfo, SoapPortInfo, SoapServiceInfo, SoapServices, SoapStyle, SoapVersion,
};
use url::Url;

use crate::error::SoapError;
use dom::Node;
pub(crate) use dom::{Pos, Qn};
pub(crate) use xsd::{Decl, Schema, Type, TypeRef, XSD_NS, builtin};

/// Documents one WSDL may span, the root included.
pub const WSDL_MAX_DOCS: usize = 32;
/// Bytes of one document.
pub const WSDL_MAX_BYTES: usize = 8 * 1024 * 1024;

const WSDL_NS: &str = "http://schemas.xmlsoap.org/wsdl/";
const WSDL2_NS: &str = "http://www.w3.org/ns/wsdl";
const SOAP11_BINDING_NS: &str = "http://schemas.xmlsoap.org/wsdl/soap/";
const SOAP12_BINDING_NS: &str = "http://schemas.xmlsoap.org/wsdl/soap12/";
const SOAP_BINDING_NS: [&str; 2] = [SOAP11_BINDING_NS, SOAP12_BINDING_NS];

/// Where a WSDL or schema document lives.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Location {
    Url(Url),
    /// Relative to the workspace root, `/`-separated.
    File(String),
}

impl Location {
    /// The target of an import written as `rel` in the document at `self`.
    fn join(&self, rel: &str) -> Result<Location, url::ParseError> {
        match self {
            Self::Url(base) => base.join(rel).map(Self::Url),
            Self::File(path) => {
                if let Ok(url) = Url::parse(rel)
                    && matches!(url.scheme(), "http" | "https")
                {
                    return Ok(Self::Url(url));
                }
                let dir = match path.rsplit_once('/') {
                    Some((dir, _)) if !rel.starts_with('/') => dir,
                    _ => "",
                };
                Ok(Self::File(normalised(dir, rel)))
            }
        }
    }
}

/// `rel` under `dir`, `/`-separated, with `.`, `..` and empty segments resolved.
fn normalised(dir: &str, rel: &str) -> String {
    let mut parts: Vec<&str> = (dir.split('/'))
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            _ => parts.push(seg),
        }
    }
    parts.join("/")
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(url) => f.write_str(url.as_str()),
            Self::File(path) => f.write_str(path),
        }
    }
}

/// Step-driven loading of a WSDL and the documents it imports, each once.
#[derive(Debug)]
pub struct Loader {
    pending: Vec<Location>,
    seen: HashSet<Location>,
    docs: Vec<Node>,
}

impl Loader {
    pub fn new(root: Location) -> Self {
        // Named like the import targets that may lead back to it.
        let root = match root {
            Location::File(path) if !path.starts_with('/') => Location::File(normalised("", &path)),
            root => root,
        };
        Self {
            seen: HashSet::from([root.clone()]),
            pending: vec![root],
            docs: Vec::new(),
        }
    }

    /// Documents still to fetch and [`add`](Self::add), in discovery order.
    pub fn pending(&self) -> Vec<Location> {
        self.pending.clone()
    }

    /// Adds the document fetched from `at` and queues the imports it names.
    pub fn add(&mut self, at: &Location, bytes: &[u8]) -> Result<(), SoapError> {
        if self.docs.len() >= WSDL_MAX_DOCS {
            return Err(SoapError::WsdlTooLarge {
                bytes: self.docs.len() as u64 + 1,
                max: WSDL_MAX_DOCS as u64,
            });
        }
        let doc = document(bytes, at)?;
        let mut imports = Vec::new();
        collect_imports(&doc, &mut imports);
        for (node, rel) in imports {
            let target = at
                .join(rel)
                .map_err(|e| node.pos.invalid(format!("import {rel}: {e}")))?;
            if self.seen.insert(target.clone()) {
                self.pending.push(target);
            }
        }
        self.seen.insert(at.clone());
        self.pending.retain(|p| p != at);
        self.docs.push(doc);
        Ok(())
    }

    /// The WSDL of every added document; each message element must be declared.
    pub fn finish(self) -> Result<Wsdl, SoapError> {
        if let Some(missing) = self.pending.first() {
            return Err(SoapError::WsdlInvalid {
                location: missing.to_string(),
                line: 0,
                column: 0,
                message: "the document was not loaded".to_owned(),
            });
        }
        let wsdl = Wsdl::build(&self.docs)?;
        for part in wsdl.messages.values().flatten() {
            if let Some(element) = &part.element
                && !wsdl.schema.elements.contains_key(element)
            {
                return Err(part.pos.invalid(undeclared("element", element)));
            }
        }
        Ok(wsdl)
    }
}

/// One WSDL document without its imports; elements are not resolved.
pub fn parse(bytes: &[u8], at: Location) -> Result<Wsdl, SoapError> {
    Wsdl::build(&[document(bytes, &at)?])
}

/// A loaded WSDL: its SOAP services and the schema of their messages.
#[derive(Debug, Clone)]
pub struct Wsdl {
    messages: BTreeMap<Qn, Vec<Part>>,
    /// Operation name → input message, per port type.
    port_types: BTreeMap<Qn, Vec<(String, Option<Qn>)>>,
    bindings: BTreeMap<Qn, Binding>,
    services: Vec<Service>,
    pub(crate) schema: Schema,
}

#[derive(Debug, Clone)]
pub(crate) struct Part {
    pub name: String,
    pub element: Option<Qn>,
    pub ty: Option<Qn>,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
struct Binding {
    /// `None` for a non-SOAP (HTTP) binding.
    version: Option<SoapVersion>,
    port_type: Option<Qn>,
    operations: Vec<BindingOperation>,
}

#[derive(Debug, Clone)]
struct BindingOperation {
    name: String,
    action: String,
    style: SoapStyle,
    /// `soap:body@namespace` of the input.
    namespace: Option<String>,
    /// `soap:header` message and part of the input.
    headers: Vec<(Qn, String)>,
}

#[derive(Debug, Clone)]
struct Service {
    name: String,
    ports: Vec<Port>,
}

#[derive(Debug, Clone)]
struct Port {
    name: String,
    binding: Option<Qn>,
    address: String,
}

/// A SOAP operation of one port, as a sample envelope needs it.
pub(crate) struct Operation<'a> {
    pub name: &'a str,
    pub version: SoapVersion,
    pub style: SoapStyle,
    pub namespace: Option<&'a str>,
    pub parts: &'a [Part],
    pub headers: Vec<&'a Part>,
}

impl Wsdl {
    /// SOAP ports only; `fetched_unix_ms` is left to the caller.
    pub fn services(&self) -> SoapServices {
        let services = self
            .services
            .iter()
            .filter_map(|service| {
                let ports: Vec<SoapPortInfo> = service
                    .ports
                    .iter()
                    .filter_map(|port| {
                        let (binding, version) = self.soap_binding(port)?;
                        Some(SoapPortInfo {
                            name: port.name.clone(),
                            version,
                            address: port.address.clone(),
                            operations: binding
                                .operations
                                .iter()
                                .map(|op| SoapOperationInfo {
                                    name: op.name.clone(),
                                    action: op.action.clone(),
                                    style: op.style,
                                    input: self.input(binding, op),
                                })
                                .collect(),
                        })
                    })
                    .collect();
                (!ports.is_empty()).then(|| SoapServiceInfo {
                    name: service.name.clone(),
                    ports,
                })
            })
            .collect();
        SoapServices {
            fetched_unix_ms: 0,
            services,
        }
    }

    pub(crate) fn operation(
        &self,
        service: &str,
        port: &str,
        operation: &str,
    ) -> Option<Operation<'_>> {
        let port = self
            .services
            .iter()
            .find(|s| s.name == service)?
            .ports
            .iter()
            .find(|p| p.name == port)?;
        let (binding, version) = self.soap_binding(port)?;
        let op = binding.operations.iter().find(|o| o.name == operation)?;
        Some(Operation {
            name: &op.name,
            version,
            style: op.style,
            namespace: op.namespace.as_deref(),
            parts: self.parts(binding, op),
            headers: op
                .headers
                .iter()
                .filter_map(|(message, part)| {
                    self.messages.get(message)?.iter().find(|p| p.name == *part)
                })
                .collect(),
        })
    }

    fn soap_binding(&self, port: &Port) -> Option<(&Binding, SoapVersion)> {
        let binding = self.bindings.get(port.binding.as_ref()?)?;
        Some((binding, binding.version?))
    }

    /// Parts of the input message of `op`.
    fn parts(&self, binding: &Binding, op: &BindingOperation) -> &[Part] {
        binding
            .port_type
            .as_ref()
            .and_then(|pt| self.port_types.get(pt))
            .and_then(|ops| ops.iter().find(|(name, _)| *name == op.name))
            .and_then(|(_, message)| self.messages.get(message.as_ref()?))
            .map_or(&[], Vec::as_slice)
    }

    /// `{ns}Local` of the body element: the rpc wrapper or the first part's element.
    fn input(&self, binding: &Binding, op: &BindingOperation) -> String {
        let (ns, local) = match op.style {
            SoapStyle::Rpc => (
                op.namespace.as_deref().unwrap_or_default(),
                op.name.as_str(),
            ),
            SoapStyle::Document => match self.parts(binding, op).first() {
                Some(Part {
                    element: Some((ns, local)),
                    ..
                }) => (ns.as_str(), local.as_str()),
                Some(part) => ("", part.name.as_str()),
                None => return String::new(),
            },
        };
        format!("{{{ns}}}{local}")
    }

    fn build(docs: &[Node]) -> Result<Self, SoapError> {
        let mut wsdl = Self {
            messages: BTreeMap::new(),
            port_types: BTreeMap::new(),
            bindings: BTreeMap::new(),
            services: Vec::new(),
            schema: Schema::default(),
        };
        for doc in docs {
            if doc.ns == XSD_NS {
                wsdl.schema.absorb(doc);
                continue;
            }
            let tns = doc.attr("targetNamespace").unwrap_or_default();
            let key = |node: &Node| {
                (
                    tns.to_owned(),
                    node.attr("name").unwrap_or_default().to_owned(),
                )
            };
            for child in doc.children.iter().filter(|c| c.ns == WSDL_NS) {
                match child.local.as_str() {
                    "types" => {
                        for schema in child.children(XSD_NS, "schema") {
                            wsdl.schema.absorb(schema);
                        }
                    }
                    "message" => {
                        let parts = child
                            .children(WSDL_NS, "part")
                            .map(|p| Part {
                                name: p.attr("name").unwrap_or_default().to_owned(),
                                element: p.qname("element").cloned(),
                                ty: p.qname("type").cloned(),
                                pos: p.pos.clone(),
                            })
                            .collect();
                        wsdl.messages.insert(key(child), parts);
                    }
                    "portType" => {
                        let ops = child
                            .children(WSDL_NS, "operation")
                            .map(|op| {
                                let input = op.children(WSDL_NS, "input").next();
                                (
                                    op.attr("name").unwrap_or_default().to_owned(),
                                    input.and_then(|i| i.qname("message")).cloned(),
                                )
                            })
                            .collect();
                        wsdl.port_types.insert(key(child), ops);
                    }
                    "binding" => {
                        wsdl.bindings.insert(key(child), binding(child));
                    }
                    "service" => wsdl.services.push(Service {
                        name: child.attr("name").unwrap_or_default().to_owned(),
                        ports: child
                            .children(WSDL_NS, "port")
                            .map(|p| Port {
                                name: p.attr("name").unwrap_or_default().to_owned(),
                                binding: p.qname("binding").cloned(),
                                address: p
                                    .child_in(&SOAP_BINDING_NS, "address")
                                    .and_then(|a| a.attr("location"))
                                    .unwrap_or_default()
                                    .to_owned(),
                            })
                            .collect(),
                    }),
                    _ => {}
                }
            }
        }
        let has_soap_port = wsdl
            .services
            .iter()
            .flat_map(|s| &s.ports)
            .any(|p| wsdl.soap_binding(p).is_some());
        if !has_soap_port {
            return Err(SoapError::NoSoapPort);
        }
        Ok(wsdl)
    }
}

fn binding(node: &Node) -> Binding {
    let soap = node.child_in(&SOAP_BINDING_NS, "binding");
    let version = soap.map(|s| {
        if s.ns == SOAP11_BINDING_NS {
            SoapVersion::Soap11
        } else {
            SoapVersion::Soap12
        }
    });
    let ns = soap.map_or("", |s| s.ns.as_str());
    let default_style = style(soap.and_then(|s| s.attr("style")), SoapStyle::Document);
    let operations = node
        .children(WSDL_NS, "operation")
        .map(|op| {
            let soap_op = op.children(ns, "operation").next();
            let input = op.children(WSDL_NS, "input").next();
            BindingOperation {
                name: op.attr("name").unwrap_or_default().to_owned(),
                action: soap_op
                    .and_then(|o| o.attr("soapAction"))
                    .unwrap_or_default()
                    .to_owned(),
                style: style(soap_op.and_then(|o| o.attr("style")), default_style),
                namespace: input
                    .and_then(|i| i.children(ns, "body").next())
                    .and_then(|b| b.attr("namespace"))
                    .map(str::to_owned),
                headers: input
                    .into_iter()
                    .flat_map(|i| i.children(ns, "header"))
                    .filter_map(|h| Some((h.qname("message")?.clone(), h.attr("part")?.to_owned())))
                    .collect(),
            }
        })
        .collect();
    Binding {
        version,
        port_type: node.qname("type").cloned(),
        operations,
    }
}

fn style(value: Option<&str>, default: SoapStyle) -> SoapStyle {
    match value {
        Some("rpc") => SoapStyle::Rpc,
        Some("document") => SoapStyle::Document,
        _ => default,
    }
}

/// The root element of a WSDL 1.1 or XML Schema document within the size limit.
fn document(bytes: &[u8], at: &Location) -> Result<Node, SoapError> {
    if bytes.len() > WSDL_MAX_BYTES {
        return Err(SoapError::WsdlTooLarge {
            bytes: bytes.len() as u64,
            max: WSDL_MAX_BYTES as u64,
        });
    }
    let root = dom::read(bytes, &at.to_string())?;
    match (root.ns.as_str(), root.local.as_str()) {
        (WSDL_NS, "definitions") | (XSD_NS, "schema") => Ok(root),
        (WSDL2_NS, _) => Err(SoapError::WsdlUnsupported {
            feature: "wsdl2".to_owned(),
        }),
        _ => Err(root.pos.invalid(format!(
            "<{}> is no WSDL 1.1 definitions nor XML schema",
            root.local
        ))),
    }
}

/// `wsdl:import@location` and `xsd:import|include|redefine@schemaLocation` under `node`.
fn collect_imports<'n>(node: &'n Node, out: &mut Vec<(&'n Node, &'n str)>) {
    for child in &node.children {
        let target = match (child.ns.as_str(), child.local.as_str()) {
            (WSDL_NS, "import") => child.attr("location"),
            (XSD_NS, "import" | "include" | "redefine") => child.attr("schemaLocation"),
            _ => None,
        };
        match target {
            Some(rel) => out.push((child, rel)),
            None => collect_imports(child, out),
        }
    }
}

pub(crate) fn undeclared(what: &str, (ns, local): &Qn) -> String {
    format!("{what} {{{ns}}}{local} is not declared")
}

#[cfg(test)]
mod tests;
