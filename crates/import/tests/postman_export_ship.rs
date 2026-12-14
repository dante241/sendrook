//! T23 (AR-91 on AC-12, AC-12.f): Postman v2.1 export loses nothing silently — each
//! field the output cannot carry gives a warning with a location (or is written);
//! the OAuth2 device-code grant survives a round trip or warns; the Postman importer
//! warns for OAuth2 parameters it cannot map.

use std::collections::BTreeSet;
use std::path::Path;

use sendrook_import::export::postman::export;
use sendrook_import::{Imported, postman};
use sendrook_model::{
    Auth, AuthPlacement, BearerAuth, Body, Collection, Diagnostic, Exported, Extra, Folder, Id,
    Item, JwtAlgorithm, JwtAuth, KeyValue, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, Request,
    RequestSettings, Variable,
};
use serde_json::json;

fn request() -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: "Get thing".into(),
        method: "GET".into(),
        url: "https://x.test/thing".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

/// Collection `Shop` / folder `Things` / request `Get thing`, nothing that needs a warning.
fn shop(request: Request) -> Collection {
    Collection {
        id: Id::new(),
        name: "Shop".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![Item::Folder(Folder {
            id: Id::new(),
            name: "Things".into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            description: String::new(),
            variables: vec![],
            headers: vec![],
            items: vec![Item::Request(request)],
            extra: Extra::new(),
            scripts: Default::default(),
        })],
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

fn folder_mut(c: &mut Collection) -> &mut Folder {
    match &mut c.items[0] {
        Item::Folder(f) => f,
        Item::Request(_) => unreachable!(),
    }
}

fn variable(prompt: bool) -> Variable {
    Variable {
        key: "tenant".into(),
        value: "acme".into(),
        enabled: true,
        prompt,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn oauth2(grant: OAuth2Grant) -> OAuth2Auth {
    OAuth2Auth {
        grant,
        token_url: "https://auth.x.test/token".into(),
        auth_url: None,
        device_url: None,
        client_id: "client-1".into(),
        client_secret: Some("{{client_secret}}".into()),
        scope: Some("read".into()),
        audience: None,
        resource: None,
        username: None,
        password: None,
        pkce: false,
        callback_url: None,
        client_auth: OAuth2ClientAuth::Basic,
        token_prefix: None,
        add_to: AuthPlacement::Header,
        auto_refresh: false,
        extra_params: None,
        extra: Extra::new(),
    }
}

fn jwt(key_path: Option<&str>) -> JwtAuth {
    JwtAuth {
        algorithm: JwtAlgorithm::Rs256,
        secret: None,
        secret_base64: false,
        private_key: None,
        key_path: key_path.map(String::from),
        header_json: None,
        payload_json: "{}".into(),
        add_to: AuthPlacement::Header,
        prefix: None,
        query_key: None,
        extra: Extra::new(),
    }
}

fn with_auth(auth: Auth) -> Collection {
    let mut r = request();
    r.auth = auth;
    shop(r)
}

fn has_location(w: &Diagnostic) -> bool {
    w.args.get("location").is_some_and(|l| !l.is_empty())
}

/// Items of `with` beyond those of `base`, matched one for one.
fn new_items<'a, T: PartialEq>(with: &'a [T], base: &[T]) -> Vec<&'a T> {
    let mut base: Vec<&T> = base.iter().collect();
    with.iter()
        .filter(|w| match base.iter().position(|b| b == w) {
            Some(i) => {
                base.remove(i);
                false
            }
            None => true,
        })
        .collect()
}

/// Warnings of `with` beyond those of `base` (same collection without the field).
fn new_warnings<'a>(with: &'a Exported, base: &Exported) -> Vec<&'a Diagnostic> {
    new_items(&with.warnings, &base.warnings)
}

/// How a field shows up in the JSON when it is written.
#[derive(Clone, Copy)]
enum Probe<'a> {
    /// Postman v2.1 has no place for it: it can only be warned.
    Never,
    /// The text holds this value.
    Exact(&'a str),
    /// The text holds this value, ignoring ASCII case.
    AnyCase(&'a str),
}

impl Probe<'_> {
    fn found(self, text: &str) -> bool {
        match self {
            Probe::Never => false,
            Probe::Exact(v) => text.contains(v),
            Probe::AnyCase(v) => text.to_ascii_lowercase().contains(&v.to_ascii_lowercase()),
        }
    }

    /// `with` holds the value and `base` does not.
    fn written(self, with: &Exported, base: &Exported) -> bool {
        self.found(&with.text) && !self.found(&base.text)
    }
}

/// Exporting `with` (holding one field `base` lacks) writes the field (and then
/// warns nothing new) or leaves it out with a new warning that has a location.
fn assert_written_or_warned(base: &Collection, with: &Collection, probe: Probe<'_>) {
    let base_out = export(base, &[]);
    let with_out = export(with, &[]);
    let new = new_warnings(&with_out, &base_out);
    if probe.written(&with_out, &base_out) {
        assert!(
            new.is_empty(),
            "field written yet warned: {new:?}\n{}",
            with_out.text
        );
    } else {
        assert!(
            new.iter().any(|w| has_location(w)),
            "field neither written nor warned with a location; warnings {:?}\n{}",
            with_out.warnings,
            with_out.text
        );
    }
}

// ---- AR-91: dropped fields ----

const COLL_HEADER: &str = "coll-hdr-7f3a";
const FOLDER_HEADER: &str = "fold-hdr-9c2e";
const TIMEOUT_MS: u64 = 48_271;
const AUDIENCE: &str = "aud-5d1b";
const RESOURCE: &str = "https://res-8e4c.x.test";
const EXTRA_PARAMS: &str = "tenant=xp-2b7f";
const KEY_PATH: &str = "keys/jwt-6a9d.pem";

fn bearer(prefix: Option<&str>) -> Auth {
    Auth::Bearer(BearerAuth {
        token: "{{token}}".into(),
        prefix: prefix.map(String::from),
        extra: Extra::new(),
    })
}

#[test]
fn collection_header_written_or_warned() {
    let base = shop(request());
    let mut with = base.clone();
    with.headers = vec![KeyValue::new("X-Tenant", COLL_HEADER)];
    assert_written_or_warned(&base, &with, Probe::Exact(COLL_HEADER));
}

#[test]
fn folder_header_written_or_warned() {
    let base = shop(request());
    let mut with = base.clone();
    folder_mut(&mut with).headers = vec![KeyValue::new("X-Tenant", FOLDER_HEADER)];
    assert_written_or_warned(&base, &with, Probe::Exact(FOLDER_HEADER));
}

#[test]
fn request_settings_change_written_or_warned() {
    let base = shop(request());
    let mut r = request();
    r.settings.timeout_ms = Some(TIMEOUT_MS);
    let with = shop(r);
    assert_written_or_warned(&base, &with, Probe::Exact(&TIMEOUT_MS.to_string()));
}

#[test]
fn disabled_auto_header_written_or_warned() {
    let base = shop(request());
    let mut r = request();
    r.disabled_auto_headers = vec!["User-Agent".into()];
    let with = shop(r);
    assert_written_or_warned(&base, &with, Probe::AnyCase("user-agent"));
}

#[test]
fn bearer_prefix_token_written_or_warned() {
    let base = with_auth(bearer(None));
    let with = with_auth(bearer(Some("Token")));
    assert_written_or_warned(&base, &with, Probe::Exact("Token"));
}

#[test]
fn variable_prompt_warned() {
    let mut base = shop(request());
    base.variables = vec![variable(false)];
    let mut with = shop(request());
    with.variables = vec![variable(true)];
    assert_written_or_warned(&base, &with, Probe::Never);
}

#[test]
fn oauth2_audience_written_or_warned() {
    let base = with_auth(Auth::Oauth2(oauth2(OAuth2Grant::ClientCredentials)));
    let mut a = oauth2(OAuth2Grant::ClientCredentials);
    a.audience = Some(AUDIENCE.into());
    let with = with_auth(Auth::Oauth2(a));
    assert_written_or_warned(&base, &with, Probe::Exact(AUDIENCE));
}

#[test]
fn oauth2_resource_written_or_warned() {
    let base = with_auth(Auth::Oauth2(oauth2(OAuth2Grant::ClientCredentials)));
    let mut a = oauth2(OAuth2Grant::ClientCredentials);
    a.resource = Some(RESOURCE.into());
    let with = with_auth(Auth::Oauth2(a));
    assert_written_or_warned(&base, &with, Probe::Exact("res-8e4c"));
}

#[test]
fn oauth2_extra_params_written_or_warned() {
    let base = with_auth(Auth::Oauth2(oauth2(OAuth2Grant::ClientCredentials)));
    let mut a = oauth2(OAuth2Grant::ClientCredentials);
    a.extra_params = Some(EXTRA_PARAMS.into());
    let with = with_auth(Auth::Oauth2(a));
    assert_written_or_warned(&base, &with, Probe::Exact("xp-2b7f"));
}

#[test]
fn jwt_key_path_written_or_warned() {
    let base = with_auth(Auth::Jwt(jwt(None)));
    let with = with_auth(Auth::Jwt(jwt(Some(KEY_PATH))));
    assert_written_or_warned(&base, &with, Probe::Exact("jwt-6a9d"));
}

/// Base: bearer on the collection, OAuth2 on the folder, JWT on the request, one
/// variable — none of the listed fields set. With: all ten listed fields set.
fn all_fields(set: bool) -> Collection {
    let mut r = request();
    let mut a = oauth2(OAuth2Grant::ClientCredentials);
    if set {
        r.settings.timeout_ms = Some(TIMEOUT_MS);
        r.disabled_auto_headers = vec!["User-Agent".into()];
        a.audience = Some(AUDIENCE.into());
        a.resource = Some(RESOURCE.into());
        a.extra_params = Some(EXTRA_PARAMS.into());
    }
    r.auth = Auth::Jwt(jwt(set.then_some(KEY_PATH)));
    let mut c = shop(r);
    c.auth = bearer(set.then_some("Token"));
    c.variables = vec![variable(set)];
    let f = folder_mut(&mut c);
    f.auth = Auth::Oauth2(a);
    if set {
        f.headers = vec![KeyValue::new("X-Tenant", FOLDER_HEADER)];
        c.headers = vec![KeyValue::new("X-Tenant", COLL_HEADER)];
    }
    c
}

#[test]
fn all_dropped_fields_together_warn_once_each() {
    let base = export(&all_fields(false), &[]);
    let with = export(&all_fields(true), &[]);
    let timeout = TIMEOUT_MS.to_string();
    let probes = [
        Probe::Exact(COLL_HEADER),
        Probe::Exact(FOLDER_HEADER),
        Probe::Exact(&timeout),
        Probe::AnyCase("user-agent"),
        Probe::Exact("Token"),
        Probe::Never,
        Probe::Exact(AUDIENCE),
        Probe::Exact("res-8e4c"),
        Probe::Exact("xp-2b7f"),
        Probe::Exact("jwt-6a9d"),
    ];
    let dropped = probes.iter().filter(|p| !p.written(&with, &base)).count();
    let located = new_warnings(&with, &base)
        .into_iter()
        .filter(|w| has_location(w))
        .count();
    assert!(
        located >= dropped,
        "{dropped} fields left out but {located} new located warnings: {:?}\n{}",
        with.warnings,
        with.text
    );
}

// ---- AC-12.f: device-code round trip ----

fn request_auth(imported: &Imported) -> &Auth {
    fn find(items: &[Item]) -> Option<&Request> {
        items.iter().find_map(|i| match i {
            Item::Request(r) => Some(r),
            Item::Folder(f) => find(&f.items),
        })
    }
    let r = imported
        .collections
        .iter()
        .find_map(|c| find(&c.items))
        .unwrap_or_else(|| panic!("no request in {imported:?}"));
    &r.auth
}

#[test]
fn oauth2_device_code_round_trip_kept_or_warned_at_export() {
    let base = export(
        &with_auth(Auth::Oauth2(oauth2(OAuth2Grant::ClientCredentials))),
        &[],
    );
    let exported = export(
        &with_auth(Auth::Oauth2(oauth2(OAuth2Grant::DeviceCode))),
        &[],
    );
    let imported = postman::parse(exported.text.as_bytes()).unwrap();
    let kept = matches!(
        request_auth(&imported),
        Auth::Oauth2(a) if a.grant == OAuth2Grant::DeviceCode
    );
    let warned = !new_warnings(&exported, &base).is_empty();
    assert!(
        kept || warned,
        "device-code grant lost silently: {:?}; export warnings {:?}",
        request_auth(&imported),
        exported.warnings
    );
}

// ---- AR-91 import side ----

fn postman_oauth2(params: serde_json::Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "info": {
            "name": "Shop",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "Get thing",
            "request": {
                "method": "GET",
                "url": "https://x.test/thing",
                "auth": {"type": "oauth2", "oauth2": params}
            }
        }]
    }))
    .unwrap()
}

#[test]
fn import_oauth2_unmapped_param_warns_with_location() {
    let row = |k: &str, v: &str| json!({"key": k, "value": v, "type": "string"});
    let mapped = vec![
        row("grant_type", "client_credentials"),
        row("accessTokenUrl", "https://auth.x.test/token"),
        row("clientId", "client-1"),
    ];
    let mut unmapped = mapped.clone();
    unmapped.push(row("refreshTokenUrl", "https://auth.x.test/refresh"));
    let base = postman::parse(&postman_oauth2(json!(mapped))).unwrap();
    let with = postman::parse(&postman_oauth2(json!(unmapped))).unwrap();
    let new = new_items(&with.warnings, &base.warnings);
    assert!(
        new.iter().any(|w| has_location(w)),
        "no warning with a location for refreshTokenUrl: {:?}",
        with.warnings
    );
}

// ---- New warning codes registered (AR-120) ----

fn repo_file(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The codes listed in the engine's `WARNING_CODES` (per-code en + vi messages are
/// enforced by `crates/engine/tests/i18n_codes.rs`).
fn registered_codes() -> BTreeSet<String> {
    let error_rs = repo_file("crates/engine/src/error.rs");
    let start = error_rs
        .find("pub const WARNING_CODES")
        .expect("WARNING_CODES in error.rs");
    let list = &error_rs[start..];
    let list = &list[list.find('[').expect("start of WARNING_CODES")..];
    let list = &list[..list.find("];").expect("end of WARNING_CODES")];
    list.split('"')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

#[test]
fn warning_codes_of_these_exports_and_import_are_registered() {
    let mut warnings = export(&all_fields(true), &[]).warnings;
    warnings.extend(
        export(
            &with_auth(Auth::Oauth2(oauth2(OAuth2Grant::DeviceCode))),
            &[],
        )
        .warnings,
    );
    let row = |k: &str, v: &str| json!({"key": k, "value": v, "type": "string"});
    let params = json!([
        row("grant_type", "client_credentials"),
        row("accessTokenUrl", "https://auth.x.test/token"),
        row("clientId", "client-1"),
        row("refreshTokenUrl", "https://auth.x.test/refresh"),
    ]);
    warnings.extend(postman::parse(&postman_oauth2(params)).unwrap().warnings);
    assert!(
        !warnings.is_empty(),
        "expected warnings from dropped fields / unmapped params"
    );
    let registered = registered_codes();
    let unregistered: BTreeSet<&str> = warnings
        .iter()
        .map(|w| w.code.as_str())
        .filter(|c| !registered.contains(*c))
        .collect();
    assert!(
        unregistered.is_empty(),
        "WARNING_CODES lacks {unregistered:?}"
    );
}

/// Fluent message ids of every `.ftl` file in `locales/<lang>`.
fn locale_ids(lang: &str) -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang);
    let mut ids = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")) {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ftl") {
            let source = std::fs::read_to_string(&path).unwrap();
            ids.extend(
                source
                    .lines()
                    .filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-'))
                    .filter_map(|l| l.split_once('='))
                    .map(|(id, _)| id.trim().to_owned()),
            );
        }
    }
    ids
}

#[test]
fn locale_message_ids_match_between_en_and_vi() {
    let (en, vi) = (locale_ids("en"), locale_ids("vi"));
    assert!(!en.is_empty());
    let only_en: Vec<_> = en.difference(&vi).collect();
    let only_vi: Vec<_> = vi.difference(&en).collect();
    assert!(
        only_en.is_empty() && only_vi.is_empty(),
        "only in en: {only_en:?}; only in vi: {only_vi:?}"
    );
}
