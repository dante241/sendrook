//! curl command lines ⇄ requests.

use sendrook_model::{
    Auth, Collection, Diagnostic, Extra, Id, Item, Request, RequestSettings, ResolvedRequest,
};

use crate::ImportError;

/// A collection holding the one request described by `input`.
pub fn parse(input: &str) -> Result<(Collection, Vec<Diagnostic>), ImportError> {
    let (request, warnings) = parse_request(input)?;
    let collection = Collection {
        id: Id::new(),
        name: request.name.clone(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items: vec![Item::Request(request)],
        extra: Extra::new(),
    };
    Ok((collection, warnings))
}

/// The request described by `input`; unsupported options become warnings.
pub fn parse_request(_input: &str) -> Result<(Request, Vec<Diagnostic>), ImportError> {
    Err(ImportError::NotCurl)
}

/// A POSIX shell curl command sending `req`.
pub fn export(_req: &ResolvedRequest) -> String {
    String::new()
}
