//! The native Request menu carries "Run Folder…" as command `run-collection` (AC-17.d);
//! its ⇧⌘R comes from the UI's bindings (`menu_set_bindings`), checked in the UI suite.

use sendrook_app::menu::{MenuEntry, labels};

#[test]
fn ac17_d_request_menu_has_run_folder_as_run_collection() {
    let bar = labels("en");
    let request = bar
        .menus
        .iter()
        .find(|m| m.title == "Request")
        .unwrap_or_else(|| {
            panic!(
                "no Request menu: {:?}",
                bar.menus.iter().map(|m| &m.title).collect::<Vec<_>>()
            )
        });
    let run = request.items.iter().find_map(|e| match e {
        MenuEntry::Command { id, label, .. } if id == "run-collection" => Some(label.clone()),
        _ => None,
    });
    assert_eq!(run.as_deref(), Some("Run Folder…"), "{:?}", request.items);
}
