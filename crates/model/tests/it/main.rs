//! Integration tests of `sendrook-model`: each top-level `tests/<file>.rs` is a module.
//! Run: `cargo test -p sendrook-model --test it <file>::`.

#[path = "../edit_scripts.rs"]
mod edit_scripts;
#[path = "../m1_logic.rs"]
mod m1_logic;
#[path = "../m2_model.rs"]
mod m2_model;
#[path = "../m3_model.rs"]
mod m3_model;
#[path = "../m3b_model.rs"]
mod m3b_model;
#[path = "../m4b_model.rs"]
mod m4b_model;
#[path = "../m4r_model.rs"]
mod m4r_model;
#[path = "../model_serde.rs"]
mod model_serde;
#[path = "../scripts_types.rs"]
mod scripts_types;
#[path = "../update_settings.rs"]
mod update_settings;
