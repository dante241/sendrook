//! Namespace-resolved element tree of one XML document.

use quick_xml::XmlVersion;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{QName, ResolveResult};
use quick_xml::reader::NsReader;

use crate::error::SoapError;

/// `(namespace, local name)`; the namespace is empty when none applies.
pub(crate) type Qn = (String, String);

/// Element nesting a document may have; deeper is `soap.wsdl_invalid`, which bounds
/// every recursion over the tree.
pub(crate) const MAX_DEPTH: usize = 256;

/// Attributes whose value is a QName, resolved in the scope of their element.
const QNAME_ATTRS: [&str; 6] = ["element", "type", "ref", "base", "message", "binding"];

/// Where a node starts, for `soap.wsdl_invalid`.
#[derive(Debug, Clone)]
pub(crate) struct Pos {
    pub location: String,
    pub line: u32,
    pub column: u32,
}

impl Pos {
    pub(crate) fn invalid(&self, message: impl Into<String>) -> SoapError {
        SoapError::WsdlInvalid {
            location: self.location.clone(),
            line: self.line,
            column: self.column,
            message: message.into(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct Node {
    pub ns: String,
    pub local: String,
    attrs: Vec<(String, String)>,
    qnames: Vec<(&'static str, Qn)>,
    pub pos: Pos,
    pub children: Vec<Node>,
}

impl Node {
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub(crate) fn qname(&self, name: &str) -> Option<&Qn> {
        self.qnames.iter().find(|(k, _)| *k == name).map(|(_, q)| q)
    }

    /// Children named `local` in namespace `ns`.
    pub(crate) fn children<'a>(
        &'a self,
        ns: &'a str,
        local: &'a str,
    ) -> impl Iterator<Item = &'a Node> {
        self.children
            .iter()
            .filter(move |c| c.ns == ns && c.local == local)
    }

    /// The first child named `local` in one of `namespaces`.
    pub(crate) fn child_in(&self, namespaces: &[&str], local: &str) -> Option<&Node> {
        self.children
            .iter()
            .find(|c| c.local == local && namespaces.contains(&c.ns.as_str()))
    }
}

/// The root element of `bytes`, which must be UTF-8.
pub(crate) fn read(bytes: &[u8], location: &str) -> Result<Node, SoapError> {
    let mut lines = Lines::default();
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let valid = std::str::from_utf8(&bytes[..e.valid_up_to()]).unwrap_or_default();
        lines
            .pos(valid, valid.len(), location)
            .invalid("the document is not UTF-8")
    })?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = NsReader::from_str(text);
    let mut stack: Vec<Node> = Vec::new();
    loop {
        let offset = reader.buffer_position() as usize;
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(e) => {
                let at = reader.error_position() as usize;
                return Err(lines.pos(text, at, location).invalid(e.to_string()));
            }
        };
        let (node, open) = match event {
            Event::Start(e) => (node(&reader, &e, lines.pos(text, offset, location))?, true),
            Event::Empty(e) => (node(&reader, &e, lines.pos(text, offset, location))?, false),
            Event::End(_) => match stack.pop() {
                Some(node) => (node, false),
                None => continue,
            },
            Event::Eof => {
                let pos = lines.pos(text, text.len(), location);
                return Err(match stack.last() {
                    Some(open) => pos.invalid(format!("<{}> is not closed", open.local)),
                    None => pos.invalid("no root element"),
                });
            }
            _ => continue,
        };
        if open {
            if stack.len() >= MAX_DEPTH {
                return Err(node
                    .pos
                    .invalid(format!("elements nested deeper than {MAX_DEPTH}")));
            }
            stack.push(node);
        } else if let Some(parent) = stack.last_mut() {
            parent.children.push(node);
        } else {
            return Ok(node);
        }
    }
}

fn node(reader: &NsReader<&[u8]>, e: &BytesStart, pos: Pos) -> Result<Node, SoapError> {
    let resolver = reader.resolver();
    let (ns, local) = resolver.resolve_element(e.name());
    let ns = namespace(ns, &pos)?;
    let local = local.as_ref().to_owned();
    let mut attrs = Vec::new();
    let mut qnames = Vec::new();
    for attr in e.attributes() {
        let attr = attr.map_err(|err| pos.invalid(err.to_string()))?;
        let key = attr.key.as_ref();
        if key == "xmlns" || key.starts_with("xmlns:") {
            continue;
        }
        let value = attr
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|err| pos.invalid(err.to_string()))?
            .into_owned();
        if let Some(name) = QNAME_ATTRS.into_iter().find(|n| *n == key) {
            let (ns, local) = resolver.resolve_element(QName(&value));
            qnames.push((name, (namespace(ns, &pos)?, local.as_ref().to_owned())));
        }
        attrs.push((key.to_owned(), value));
    }
    Ok(Node {
        ns,
        local,
        attrs,
        qnames,
        pos,
        children: Vec::new(),
    })
}

fn namespace(ns: ResolveResult, pos: &Pos) -> Result<String, SoapError> {
    match ns {
        ResolveResult::Bound(ns) => Ok(ns.as_ref().to_owned()),
        ResolveResult::Unbound => Ok(String::new()),
        ResolveResult::Unknown(prefix) => {
            Err(pos.invalid(format!("namespace prefix {prefix} is not declared")))
        }
    }
}

/// Line and column of byte offsets, counted forward from the last offset asked.
#[derive(Default)]
struct Lines {
    offset: usize,
    line: u32,
    column: u32,
}

impl Lines {
    fn pos(&mut self, text: &str, offset: usize, location: &str) -> Pos {
        let offset = text.floor_char_boundary(offset);
        if offset < self.offset || self.line == 0 {
            *self = Self {
                offset: 0,
                line: 1,
                column: 1,
            };
        }
        for c in text[self.offset..offset].chars() {
            if c == '\n' {
                self.line += 1;
                self.column = 1;
            } else {
                self.column += 1;
            }
        }
        self.offset = offset;
        Pos {
            location: location.to_owned(),
            line: self.line,
            column: self.column,
        }
    }
}
