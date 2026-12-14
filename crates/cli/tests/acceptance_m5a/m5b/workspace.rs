//! The `shop-api` files of the fixture, written in the on-disk layout over a workspace
//! made by `sendrook init`.

use std::fs;
use std::path::Path;

use sendrook_model::{
    Auth, Body, Environment, Extra, Id, KeyValue, RawLang, Request, RequestSettings, Scripts,
    Variable, to_yaml,
};

use super::support::{BINARY, BROKEN, GET_CUSTOMER, SLOW_FILE};

const CUSTOMERS_PRE: &str = r#"pm.collectionVariables.set("seen", String(Number(pm.collectionVariables.get("seen")) + 1));"#;
const GET_CUSTOMER_POST: &str = r#"pm.test("status 200", () => pm.response.to.have.status(200)); pm.environment.set("last", pm.response.json().id); console.log("token", pm.environment.get("token"));"#;
const CREATE_ORDER_PRE: &str = r#"pm.variables.set("it", String(pm.info.iteration)); pm.variables.set("count", String(pm.info.iterationCount)); pm.variables.set("keys", Object.keys(pm.iterationData.toObject()).join("+"));"#;
const CREATE_ORDER_POST: &str = r#"pm.test("echo customer", () => pm.expect(pm.response.json().json.customer).to.eql(pm.iterationData.has("customer") ? pm.iterationData.get("customer") : pm.environment.get("customer")));"#;
const MISSING_POST: &str = r#"pm.test("found", () => pm.response.to.have.status(200));"#;
const THROWS_PRE: &str = r#"throw new Error("boom");"#;
const LATE_POST: &str = "pm.test(\"first\", () => {});\nthrow new Error(\"late\");";
const PING_POST: &str =
    r#"pm.test("ping < ok & \"fast\"", () => pm.response.to.have.status(200));"#;
const ORDER_BODY: &str =
    r#"{"customer":"{{customer}}","tier":"{{tier}}","seen":"{{seen}}","last":"{{last}}"}"#;

// ---------------------------------------------------------------- model

fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

fn scripts(pre_request: &str, post_response: &str) -> Scripts {
    Scripts {
        pre_request: pre_request.into(),
        post_response: post_response.into(),
        ..Scripts::default()
    }
}

pub fn request(name: &str, method: &str, url: &str) -> Request {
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
        name: name.into(),
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        scripts: Scripts::default(),
        extra: Extra::new(),
        assertions: vec![],
    }
}

fn with_scripts(mut r: Request, pre_request: &str, post_response: &str) -> Request {
    r.scripts = scripts(pre_request, post_response);
    r
}

/// `_collection.yaml` / `_folder.yaml` text.
fn node(name: &str, variables: &[Variable], s: Scripts, order: &[&str]) -> String {
    let mut out = format!("id: {}\nname: {name}\n", Id::new());
    if !variables.is_empty() {
        out.push_str(&nested("variables", to_yaml(&variables.to_vec()).unwrap()));
    }
    if !s.pre_request.is_empty() || !s.post_response.is_empty() {
        out.push_str(&nested("scripts", to_yaml(&s).unwrap()));
    }
    if !order.is_empty() {
        out.push_str("order:\n");
        for o in order {
            out.push_str(&format!("- {o}\n"));
        }
    }
    out
}

/// `key:` followed by the YAML text `value` indented under it.
fn nested(key: &str, value: String) -> String {
    let mut out = format!("{key}:\n");
    for line in value.lines() {
        out.push_str(&format!("  {line}\n"));
    }
    out
}

/// `Binary` as the fixture writes it.
pub fn binary_request() -> Request {
    request("Binary", "GET", "{{baseUrl}}/bin")
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Writes `r` as the request file `rel` under `root`.
pub fn write_request(root: &Path, rel: &str, r: &Request) {
    write(root, rel, &to_yaml(r).unwrap());
}

/// Adds the collections, their order and `Staging` (server at `base`) to the workspace at
/// `root`.
pub fn write_shop(root: &Path, base: &str) {
    let manifest = root.join("sendrook.yaml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("order:\n- shop\n- broken\n- slow\n- empty\n");
    fs::write(&manifest, text).unwrap();

    let none = Scripts::default();
    write(
        root,
        "collections/shop/_collection.yaml",
        &node(
            "Shop",
            &[var("seen", "0")],
            none.clone(),
            &["customers", "create-order", "admin"],
        ),
    );
    write(
        root,
        "collections/shop/customers/_folder.yaml",
        &node(
            "Customers",
            &[],
            scripts(CUSTOMERS_PRE, ""),
            &["get-customer"],
        ),
    );
    let mut get = request("Get customer", "GET", "{{baseUrl}}/customers/{{customer}}");
    get.headers = vec![KeyValue::new("X-Token", "{{token}}")];
    write_request(
        root,
        GET_CUSTOMER,
        &with_scripts(get, "", GET_CUSTOMER_POST),
    );
    let mut order = request("Create order", "POST", "{{baseUrl}}/echo");
    order.headers = vec![
        KeyValue::new("X-It", "{{it}}"),
        KeyValue::new("X-Count", "{{count}}"),
        KeyValue::new("X-Keys", "{{keys}}"),
    ];
    order.body = Body::Raw {
        lang: RawLang::Json,
        text: ORDER_BODY.into(),
        extra: Extra::new(),
    };
    write_request(
        root,
        "collections/shop/create-order.req.yaml",
        &with_scripts(order, CREATE_ORDER_PRE, CREATE_ORDER_POST),
    );
    write(
        root,
        "collections/shop/admin/_folder.yaml",
        &node("Admin", &[], none.clone(), &["stats", "binary"]),
    );
    write_request(
        root,
        "collections/shop/admin/stats.req.yaml",
        &request("Stats", "GET", "{{baseUrl}}/plain?it={{it}}"),
    );
    write_request(root, BINARY, &binary_request());

    let broken = [
        (
            "missing",
            with_scripts(
                request("Missing", "GET", "{{baseUrl}}/status/404"),
                "",
                MISSING_POST,
            ),
        ),
        ("down", request("Down", "GET", "http://127.0.0.1:1/")),
        (
            "throws",
            with_scripts(
                request("Throws", "GET", "{{baseUrl}}/plain"),
                THROWS_PRE,
                "",
            ),
        ),
        (
            "late",
            with_scripts(request("Late", "GET", "{{baseUrl}}/plain"), "", LATE_POST),
        ),
        (
            "ping",
            with_scripts(request("Ping", "GET", "{{baseUrl}}/plain"), "", PING_POST),
        ),
        (
            "needs-prompt",
            request("Needs prompt", "GET", "{{baseUrl}}/plain?who={{who}}"),
        ),
        (
            "never",
            request("Never", "GET", "{{baseUrl}}/plain?never=1"),
        ),
    ];
    let order: Vec<&str> = broken.iter().map(|(f, _)| *f).collect();
    write(
        root,
        "collections/broken/_collection.yaml",
        &node("Broken", &[], none.clone(), &order),
    );
    for (file, r) in &broken {
        write_request(root, &format!("{BROKEN}/{file}.req.yaml"), r);
    }

    write(
        root,
        "collections/slow/_collection.yaml",
        &node("Slow", &[], none.clone(), &["slow", "after"]),
    );
    write_request(root, SLOW_FILE, &request("Slow", "GET", "{{baseUrl}}/slow"));
    write_request(
        root,
        "collections/slow/after.req.yaml",
        &request("After", "GET", "{{baseUrl}}/plain?after=1"),
    );
    write(
        root,
        "collections/empty/_collection.yaml",
        &node("Empty", &[], none, &[]),
    );

    let mut who = var("who", "");
    who.prompt = true;
    let staging = Environment {
        id: Id::new(),
        name: "Staging".into(),
        color: None,
        variables: vec![
            var("baseUrl", base),
            var("customer", "anon"),
            var("tier", "basic"),
            var("token", "t-plain"),
            who,
        ],
        extra: Extra::new(),
    };
    write(
        root,
        "environments/staging.env.yaml",
        &to_yaml(&staging).unwrap(),
    );
}
