fn main() {
    // `generate_context!` requires `frontendDist` to exist even before the UI was built.
    if let Err(err) = std::fs::create_dir_all("../ui/dist") {
        println!("cargo::warning=cannot create ../ui/dist: {err}");
    }
    tauri_build::build();
}
