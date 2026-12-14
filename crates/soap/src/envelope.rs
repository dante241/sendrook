//! Sample request envelopes for a WSDL operation.

use std::fmt::Write as _;

use quick_xml::escape::escape;
use sendrook_model::{SoapStyle, SoapVersion};

use crate::error::SoapError;
use crate::wsdl::{Decl, Part, Pos, Qn, Schema, Type, TypeRef, Wsdl, XSD_NS, builtin, undeclared};

/// Depth at which nested complex elements stop as `<x/>`; the input element is depth 0.
const MAX_DEPTH: usize = 3;
/// Bytes of output after which complex elements stop as `<x/>`, so a wide type
/// cannot make the sample huge.
const MAX_SAMPLE_BYTES: usize = 1024 * 1024;
/// Hops through simple-type bases before giving up on a default value.
const MAX_BASE_HOPS: usize = 16;

const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const SOAP12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

/// A 2-space indented sample envelope for `operation` of `service`/`port`, with
/// type defaults (string `""`, number `0`, boolean `false`, dateTime epoch, first
/// enumeration value) and `<!-- optional -->` before each `minOccurs="0"` element.
pub fn skeleton(
    wsdl: &Wsdl,
    service: &str,
    port: &str,
    operation: &str,
) -> Result<String, SoapError> {
    let op =
        wsdl.operation(service, port, operation)
            .ok_or_else(|| SoapError::OperationNotFound {
                operation: format!("{service}/{port}/{operation}"),
            })?;
    let mut w = Writer {
        schema: &wsdl.schema,
        out: String::new(),
        namespaces: Vec::new(),
    };
    for part in &op.headers {
        w.part(part, 0, 2)?;
    }
    let header = std::mem::take(&mut w.out);
    match (op.style, op.namespace.filter(|ns| !ns.is_empty())) {
        (SoapStyle::Rpc, ns) => {
            let wrapper = match ns {
                Some(_) => format!("rpc:{}", op.name),
                None => op.name.to_owned(),
            };
            let xmlns = ns.map_or(String::new(), |ns| format!(" xmlns:rpc=\"{}\"", escape(ns)));
            w.line(2, &format!("<{wrapper}{xmlns}>"));
            for part in op.parts {
                w.part(part, 1, 3)?;
            }
            w.line(2, &format!("</{wrapper}>"));
        }
        (SoapStyle::Document, _) => {
            for part in op.parts {
                w.part(part, 0, 2)?;
            }
        }
    }
    let env = match op.version {
        SoapVersion::Soap11 => SOAP11_NS,
        SoapVersion::Soap12 => SOAP12_NS,
    };
    let mut xml = format!("<soap:Envelope xmlns:soap=\"{env}\"");
    for (i, ns) in w.namespaces.iter().enumerate() {
        write!(xml, " xmlns:{}=\"{}\"", prefix(i), escape(ns.as_str())).expect("write to String");
    }
    xml.push_str(">\n");
    if !header.is_empty() {
        xml.push_str("  <soap:Header>\n");
        xml.push_str(&header);
        xml.push_str("  </soap:Header>\n");
    }
    xml.push_str("  <soap:Body>\n");
    xml.push_str(&w.out);
    xml.push_str("  </soap:Body>\n</soap:Envelope>\n");
    Ok(xml)
}

/// `tns` for the first namespace used, `ns1`, `ns2`, … after it.
fn prefix(i: usize) -> String {
    if i == 0 {
        "tns".to_owned()
    } else {
        format!("ns{i}")
    }
}

/// Content of an element: text, or child declarations.
enum Shape<'a> {
    Simple(&'a str),
    Complex(&'a [Decl]),
}

struct Writer<'a> {
    schema: &'a Schema,
    out: String,
    /// Namespaces in order of first use; the index picks the prefix.
    namespaces: Vec<String>,
}

impl<'a> Writer<'a> {
    fn line(&mut self, level: usize, text: &str) {
        self.out.push_str(&"  ".repeat(level));
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// A message part: its global element, else an unprefixed element of its type.
    fn part(&mut self, part: &'a Part, depth: usize, level: usize) -> Result<(), SoapError> {
        if let Some(element) = &part.element {
            let decl = self
                .schema
                .elements
                .get(element)
                .ok_or_else(|| part.pos.invalid(undeclared("element", element)))?;
            return self.decl(decl, depth, level);
        }
        let shape = match &part.ty {
            Some(ty) => self.named(ty, &part.pos, 0)?,
            None => Shape::Simple(""),
        };
        self.element(&part.name, shape, depth, level)
    }

    fn decl(&mut self, decl: &'a Decl, depth: usize, level: usize) -> Result<(), SoapError> {
        let target = match &decl.ty {
            TypeRef::Ref(element) => self
                .schema
                .elements
                .get(element)
                .ok_or_else(|| decl.pos.invalid(undeclared("element", element)))?,
            _ => decl,
        };
        if decl.optional {
            self.line(level, "<!-- optional -->");
        }
        let name = match target.ns.as_deref().filter(|ns| !ns.is_empty()) {
            Some(ns) => format!("{}:{}", self.prefix(ns), target.name),
            None => target.name.clone(),
        };
        let shape = match &target.ty {
            TypeRef::Named(ty) => self.named(ty, &target.pos, 0)?,
            TypeRef::Inline(ty) => self.shape(ty, &target.pos, 0)?,
            TypeRef::Ref(_) | TypeRef::Any => Shape::Simple(""),
        };
        self.element(&name, shape, depth, level)
    }

    fn element(
        &mut self,
        name: &str,
        shape: Shape<'a>,
        depth: usize,
        level: usize,
    ) -> Result<(), SoapError> {
        match shape {
            Shape::Simple(value) => {
                self.line(level, &format!("<{name}>{}</{name}>", escape(value)))
            }
            Shape::Complex(children)
                if depth >= MAX_DEPTH
                    || children.is_empty()
                    || self.out.len() >= MAX_SAMPLE_BYTES =>
            {
                self.line(level, &format!("<{name}/>"))
            }
            Shape::Complex(children) => {
                self.line(level, &format!("<{name}>"));
                for child in children {
                    self.decl(child, depth + 1, level + 1)?;
                }
                self.line(level, &format!("</{name}>"));
            }
        }
        Ok(())
    }

    fn named(&self, ty: &'a Qn, pos: &Pos, hops: usize) -> Result<Shape<'a>, SoapError> {
        if ty.0 == XSD_NS {
            return Ok(Shape::Simple(builtin(&ty.1)));
        }
        let found = self
            .schema
            .types
            .get(ty)
            .ok_or_else(|| pos.invalid(undeclared("type", ty)))?;
        self.shape(found, pos, hops)
    }

    fn shape(&self, ty: &'a Type, pos: &Pos, hops: usize) -> Result<Shape<'a>, SoapError> {
        Ok(match ty {
            Type::Complex(children) => Shape::Complex(children),
            Type::Simple {
                first: Some(value), ..
            } => Shape::Simple(value),
            Type::Simple {
                base: Some(base), ..
            } if hops < MAX_BASE_HOPS => self.named(base, pos, hops + 1)?,
            Type::Simple { .. } => Shape::Simple(""),
        })
    }

    fn prefix(&mut self, ns: &str) -> String {
        let i = match self.namespaces.iter().position(|n| n == ns) {
            Some(i) => i,
            None => {
                self.namespaces.push(ns.to_owned());
                self.namespaces.len() - 1
            }
        };
        prefix(i)
    }
}

#[cfg(test)]
mod tests;
