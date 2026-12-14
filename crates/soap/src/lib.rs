//! SOAP without IO: WSDL 1.1 loading into a service tree, sample envelopes for an
//! operation and SOAP 1.1/1.2 fault parsing. The engine fetches the documents.

pub mod envelope;
pub mod error;
pub mod fault;
#[cfg(feature = "fixture")]
pub mod fixture;
pub mod wsdl;
