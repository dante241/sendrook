//! Patches of `cv-api` applied before it is opened (see [`super::cv_with`]).

use sendrook_model::{Auth, Collection, Example, ExportFormat};

use super::{folder_mut, kv, request_mut, var};

/// A masked spot of `cv-api`: its name, a patch taking it away, the formats it shows in.
pub type Spot = (
    &'static str,
    fn(&mut Collection, &mut Example),
    &'static [ExportFormat],
);

/// The collection header `X-Api-Key`, `Login`'s Basic auth and the example's `Set-Cookie`.
pub fn masked_spots() -> [Spot; 3] {
    use ExportFormat::{Har, Openapi3};
    [
        (
            "collection X-Api-Key",
            |c, _| c.headers.clear(),
            &[Har, Openapi3],
        ),
        (
            "Login Basic",
            |c, _| request_mut(&mut c.items, "Login").auth = Auth::Inherit,
            &[Har],
        ),
        (
            "example Set-Cookie",
            |_, e| e.response.headers.retain(|h| h.0 != "Set-Cookie"),
            &[Har, Openapi3],
        ),
    ]
}

/// No collection headers.
pub fn no_collection_header(c: &mut Collection, _: &mut Example) {
    c.headers.clear();
}

/// Folder `Users` also sends `key: value`.
pub fn users_header(c: &mut Collection, key: &str, value: &str) {
    folder_mut(c, "Users").headers.push(kv(key, value));
}

/// Folder `Auth` has its own `baseUrl`.
pub fn auth_base_url(c: &mut Collection, _: &mut Example) {
    folder_mut(c, "Auth")
        .variables
        .push(var("baseUrl", "http://auth.local"));
}
