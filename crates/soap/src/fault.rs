//! SOAP 1.1 and 1.2 faults read from a response body.

use quick_xml::XmlVersion;
use quick_xml::escape::unescape;
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};
use quick_xml::reader::NsReader;
use sendrook_model::SoapVersion;

/// Bytes of `detail` kept before the cut marked with `…`.
pub const FAULT_DETAIL_MAX: usize = 4096;

const SOAP11_NS: &str = "http://schemas.xmlsoap.org/soap/envelope/";
const SOAP12_NS: &str = "http://www.w3.org/2003/05/soap-envelope";

/// A SOAP fault. 1.2 `Code/Value`, `Subcode/Value`, `Reason/Text`, `Role` and
/// `Detail` map to the 1.1 `faultcode`, -, `faultstring`, `faultactor` and `detail`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub version: SoapVersion,
    pub code: String,
    pub subcode: Option<String>,
    pub reason: String,
    pub actor: Option<String>,
    /// The child XML of `detail` verbatim, cut at [`FAULT_DETAIL_MAX`].
    pub detail: Option<String>,
}

/// The fault of a SOAP envelope; `None` when `body` is no envelope or holds no fault.
pub fn parse(body: &[u8]) -> Option<Fault> {
    let mut reader = NsReader::from_reader(body);
    let version = loop {
        match reader.read_resolved_event().ok()? {
            (ns, Event::Start(e)) if e.local_name().as_ref() == "Envelope" => {
                break match ns {
                    ResolveResult::Bound(Namespace(SOAP11_NS)) => SoapVersion::Soap11,
                    ResolveResult::Bound(Namespace(SOAP12_NS)) => SoapVersion::Soap12,
                    _ => return None,
                };
            }
            (_, Event::Decl(_) | Event::Comment(_) | Event::PI(_) | Event::DocType(_)) => {}
            (_, Event::Text(t)) if t.trim().is_empty() => {}
            _ => return None,
        }
    };
    let env_ns = if version.is_soap11() {
        SOAP11_NS
    } else {
        SOAP12_NS
    };
    loop {
        match reader.read_resolved_event().ok()? {
            (ResolveResult::Bound(Namespace(ns)), Event::Start(e))
                if ns == env_ns && e.local_name().as_ref() == "Fault" =>
            {
                break;
            }
            (_, Event::Eof) => return None,
            _ => {}
        }
    }
    let mut fault = Fault {
        version,
        code: String::new(),
        subcode: None,
        reason: String::new(),
        actor: None,
        detail: None,
    };
    let mut reasons: Vec<(bool, String)> = Vec::new();
    loop {
        let e = match reader.read_event().ok()? {
            Event::Start(e) => e,
            Event::End(_) => break,
            Event::Eof => return None,
            _ => continue,
        };
        match e.local_name().as_ref() {
            "faultcode" => fault.code = text(&mut reader, &e)?,
            "faultstring" => fault.reason = text(&mut reader, &e)?,
            "faultactor" | "Role" => fault.actor = Some(text(&mut reader, &e)?),
            "detail" | "Detail" => {
                let span = reader.read_to_end(e.name()).ok()?;
                let inner = body.get(span.start as usize..span.end as usize)?;
                fault.detail = Some(cut(std::str::from_utf8(inner).ok()?.trim()));
            }
            "Code" => (fault.code, fault.subcode) = code12(&mut reader)?,
            "Reason" => {
                while let Some(t) = child(&mut reader)? {
                    if t.local_name().as_ref() == "Text" {
                        let en = is_english(&t);
                        reasons.push((en, text(&mut reader, &t)?));
                    } else {
                        reader.read_to_end(t.name()).ok()?;
                    }
                }
            }
            _ => {
                reader.read_to_end(e.name()).ok()?;
            }
        }
    }
    let english = reasons.iter().position(|(en, _)| *en);
    if let Some(i) = english.or((!reasons.is_empty()).then_some(0)) {
        fault.reason = reasons.swap_remove(i).1;
    }
    Some(fault)
}

/// The next child start of the current element, `None` at its end.
fn child<'i>(reader: &mut NsReader<&'i [u8]>) -> Option<Option<BytesStart<'i>>> {
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => return Some(Some(e)),
            Event::End(_) => return Some(None),
            Event::Eof => return None,
            _ => {}
        }
    }
}

/// 1.2 `Code`: its `Value` and the `Value` of its first `Subcode`.
fn code12(reader: &mut NsReader<&[u8]>) -> Option<(String, Option<String>)> {
    let (mut code, mut subcode) = (String::new(), None);
    while let Some(e) = child(reader)? {
        match e.local_name().as_ref() {
            "Value" => code = text(reader, &e)?,
            "Subcode" => {
                while let Some(s) = child(reader)? {
                    if s.local_name().as_ref() == "Value" {
                        subcode = Some(text(reader, &s)?);
                    } else {
                        reader.read_to_end(s.name()).ok()?;
                    }
                }
            }
            _ => {
                reader.read_to_end(e.name()).ok()?;
            }
        }
    }
    Some((code, subcode))
}

fn text(reader: &mut NsReader<&[u8]>, start: &BytesStart) -> Option<String> {
    let raw = reader.read_text(start.name()).ok()?;
    Some(unescape(&raw).ok()?.trim().to_owned())
}

fn is_english(start: &BytesStart) -> bool {
    let Ok(Some(lang)) = start.try_get_attribute("xml:lang") else {
        return false;
    };
    lang.normalized_value(XmlVersion::Implicit1_0)
        .is_ok_and(|l| l.eq_ignore_ascii_case("en") || l.to_ascii_lowercase().starts_with("en-"))
}

fn cut(detail: &str) -> String {
    if detail.len() <= FAULT_DETAIL_MAX {
        return detail.to_owned();
    }
    let end = detail.floor_char_boundary(FAULT_DETAIL_MAX);
    format!("{}…", &detail[..end])
}

#[cfg(test)]
mod tests;
