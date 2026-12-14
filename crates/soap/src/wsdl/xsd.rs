//! The XML Schema subset a sample envelope needs: elements, complex and simple types.

use std::collections::BTreeMap;

use super::dom::{Node, Pos, Qn};

pub(crate) const XSD_NS: &str = "http://www.w3.org/2001/XMLSchema";

/// Global elements and named types of every loaded schema.
#[derive(Debug, Clone, Default)]
pub(crate) struct Schema {
    pub elements: BTreeMap<Qn, Decl>,
    pub types: BTreeMap<Qn, Type>,
}

/// An element declaration.
#[derive(Debug, Clone)]
pub(crate) struct Decl {
    pub name: String,
    /// `None` for an unqualified local element.
    pub ns: Option<String>,
    pub ty: TypeRef,
    /// `minOccurs="0"`.
    pub optional: bool,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
pub(crate) enum TypeRef {
    Named(Qn),
    /// `ref` to a global element.
    Ref(Qn),
    Inline(Type),
    /// No type: any content.
    Any,
}

#[derive(Debug, Clone)]
pub(crate) enum Type {
    /// Child elements in document order.
    Complex(Vec<Decl>),
    /// The first enumeration value, else the restriction base.
    Simple {
        first: Option<String>,
        base: Option<Qn>,
    },
}

impl Schema {
    /// Adds the top-level declarations of an `xsd:schema` element.
    pub(crate) fn absorb(&mut self, schema: &Node) {
        let tns = schema.attr("targetNamespace").unwrap_or_default();
        let form = Form {
            tns,
            qualified: schema.attr("elementFormDefault") == Some("qualified"),
        };
        for child in schema.children.iter().filter(|c| c.ns == XSD_NS) {
            let Some(name) = child.attr("name") else {
                continue;
            };
            let key = (tns.to_owned(), name.to_owned());
            match child.local.as_str() {
                "element" => {
                    self.elements.insert(key, form.decl(child, true));
                }
                "complexType" => {
                    self.types.insert(key, form.complex(child));
                }
                "simpleType" => {
                    self.types.insert(key, simple(child));
                }
                _ => {}
            }
        }
    }
}

/// Default text of a built-in XSD type.
pub(crate) fn builtin(local: &str) -> &'static str {
    match local {
        "boolean" => "false",
        "dateTime" => "1970-01-01T00:00:00Z",
        "date" => "1970-01-01",
        "time" => "00:00:00",
        "decimal" | "float" | "double" | "integer" | "int" | "long" | "short" | "byte"
        | "nonNegativeInteger" | "nonPositiveInteger" | "positiveInteger" | "negativeInteger"
        | "unsignedLong" | "unsignedInt" | "unsignedShort" | "unsignedByte" => "0",
        _ => "",
    }
}

/// Namespace rules of the schema a declaration sits in.
struct Form<'a> {
    tns: &'a str,
    qualified: bool,
}

impl Form<'_> {
    fn decl(&self, node: &Node, global: bool) -> Decl {
        let inline = |local| node.children(XSD_NS, local).next();
        let ty = if let Some(r) = node.qname("ref") {
            TypeRef::Ref(r.clone())
        } else if let Some(t) = node.qname("type") {
            TypeRef::Named(t.clone())
        } else if let Some(c) = inline("complexType") {
            TypeRef::Inline(self.complex(c))
        } else if let Some(s) = inline("simpleType") {
            TypeRef::Inline(simple(s))
        } else {
            TypeRef::Any
        };
        let qualified = match node.attr("form") {
            Some(form) => form == "qualified",
            None => self.qualified,
        };
        Decl {
            name: node.attr("name").unwrap_or_default().to_owned(),
            ns: (global || qualified).then(|| self.tns.to_owned()),
            ty,
            optional: node.attr("minOccurs") == Some("0"),
            pos: node.pos.clone(),
        }
    }

    fn complex(&self, node: &Node) -> Type {
        let mut children = Vec::new();
        self.collect(&node.children, &mut children);
        Type::Complex(children)
    }

    /// Element declarations under model groups; a `choice` keeps its first branch.
    fn collect(&self, nodes: &[Node], out: &mut Vec<Decl>) {
        for node in nodes.iter().filter(|n| n.ns == XSD_NS) {
            match node.local.as_str() {
                "element" => out.push(self.decl(node, false)),
                "sequence" | "all" | "complexContent" | "extension" | "restriction" => {
                    self.collect(&node.children, out)
                }
                "choice" => {
                    let first = node
                        .children
                        .iter()
                        .find(|c| c.ns == XSD_NS && c.local != "annotation");
                    if let Some(first) = first {
                        self.collect(std::slice::from_ref(first), out);
                    }
                }
                _ => {}
            }
        }
    }
}

fn simple(node: &Node) -> Type {
    let restriction = node.children(XSD_NS, "restriction").next();
    Type::Simple {
        first: restriction
            .and_then(|r| r.children(XSD_NS, "enumeration").next())
            .and_then(|e| e.attr("value"))
            .map(str::to_owned),
        base: restriction.and_then(|r| r.qname("base")).cloned(),
    }
}
