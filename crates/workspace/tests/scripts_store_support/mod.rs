//! Fixture for the script storage tests: workspace `Demo` → collection `API` → folder
//! `Users` → request `Echo user`, plus a request `Plain` without scripts at the root.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Collection, Folder, Item, Request, Scripts,
};
use sendrook_workspace::{Opened, create, save};

use crate::common::{collection, folder, request};

/// The five post-response lines of `Echo user`.
pub const ECHO_POST: [&str; 5] = [
    "const res = pm.response.json();",
    "pm.test(\"echoes name\", () => pm.expect(res.json.name).to.eql(\"Sendrook\"));",
    "pm.test(\"status 200\", () => pm.response.to.have.status(200));",
    "pm.environment.set(\"lastUser\", res.json.name);",
    "console.log(\"lastUser =\", JSON.stringify(pm.environment.get(\"lastUser\")));",
];

pub fn post(code: &str) -> Scripts {
    Scripts {
        post_response: code.into(),
        ..Scripts::default()
    }
}

pub fn pre(code: &str) -> Scripts {
    Scripts {
        pre_request: code.into(),
        ..Scripts::default()
    }
}

/// An enabled assertion row without unknown keys.
pub fn row(target: AssertTarget, op: AssertOp, expected: &str) -> Assertion {
    Assertion {
        target,
        op,
        expected: expected.into(),
        enabled: true,
        extra: Default::default(),
    }
}

/// Saves the fixture tree (no scripts anywhere) and returns it opened as created.
pub fn demo(dir: &Path) -> Opened {
    let mut o = create(dir, "Demo").unwrap();
    o.workspace.collections.push(collection(
        "API",
        vec![
            Item::Folder(folder("Users", vec![Item::Request(request("Echo user"))])),
            Item::Request(request("Plain")),
        ],
    ));
    save(&o.workspace, dir, &mut o.file_index).unwrap();
    o
}

pub fn coll(o: &mut Opened) -> &mut Collection {
    &mut o.workspace.collections[0]
}

pub fn fold(o: &mut Opened) -> &mut Folder {
    match &mut coll(o).items[0] {
        Item::Folder(f) => f,
        Item::Request(_) => panic!("expected folder"),
    }
}

pub fn echo(o: &mut Opened) -> &mut Request {
    match &mut fold(o).items[0] {
        Item::Request(r) => r,
        Item::Folder(_) => panic!("expected request"),
    }
}

pub fn plain(o: &mut Opened) -> &mut Request {
    match &mut coll(o).items[1] {
        Item::Request(r) => r,
        Item::Folder(_) => panic!("expected request"),
    }
}

/// Absolute paths of `_collection.yaml`, `_folder.yaml` and the `Echo user` request file.
pub fn files(dir: &Path, o: &mut Opened) -> (PathBuf, PathBuf, PathBuf) {
    let ids = (coll(o).id, fold(o).id, echo(o).id);
    let path = |id| dir.join(o.file_index.path(id).expect("indexed"));
    (path(ids.0), path(ids.1), path(ids.2))
}

pub fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Appends a top-level `scripts:` key, as an older version wrote it, to a saved file.
pub fn append(path: &Path, yaml: &str) {
    let mut t = text(path);
    assert!(!t.contains("scripts:"), "{t}");
    if !t.ends_with('\n') {
        t.push('\n');
    }
    t.push_str(yaml);
    fs::write(path, t).unwrap();
}

/// `Legacy`: a pre-request event with a two-line `exec` array and a test event whose
/// `exec` is a string.
pub const LEGACY_REQUEST: &str = "scripts:
- listen: prerequest
  script:
    type: text/javascript
    exec:
    - 'pm.variables.set(\"a\", \"1\");'
    - 'pm.variables.set(\"b\", \"2\");'
- listen: test
  script:
    type: text/javascript
    exec: 'pm.test(\"legacy\", () => {});'
";

/// Two pre-request events (in order) and one event of a kind Sendrook does not run.
pub const LEGACY_FOLDER: &str = "scripts:
- listen: prerequest
  script:
    exec:
    - 'first();'
- listen: beforeQuery
  script:
    exec:
    - 'kept();'
- listen: prerequest
  script:
    exec:
    - 'second();'
";

pub const LEGACY_COLLECTION: &str = "scripts:
- listen: test
  script:
    exec:
    - 'one();'
    - 'two();'
";
