//! Generates `$OUT_DIR/locales.rs`: every `locales/<lang>/<area>.ftl` file of the
//! repository embedded as `(lang, area, source)`, sorted by language then area.

use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR")?).join("../../locales");
    let root = root.canonicalize()?;
    println!("cargo::rerun-if-changed={}", root.display());

    let mut files: Vec<(String, String, PathBuf)> = Vec::new();
    for lang in fs::read_dir(&root)? {
        let lang = lang?.path();
        if !lang.is_dir() {
            continue;
        }
        println!("cargo::rerun-if-changed={}", lang.display());
        let Some(lang_name) = lang.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        for file in fs::read_dir(&lang)? {
            let file = file?.path();
            if file.extension().and_then(|e| e.to_str()) != Some("ftl") {
                continue;
            }
            let Some(area) = file.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            println!("cargo::rerun-if-changed={}", file.display());
            files.push((lang_name.to_owned(), area.to_owned(), file.clone()));
        }
    }
    files.sort();

    let mut out = String::from("pub(crate) const LOCALES: &[(&str, &str, &str)] = &[\n");
    for (lang, area, path) in &files {
        let path = path.to_str().ok_or("locale path is not UTF-8")?;
        writeln!(out, "    ({lang:?}, {area:?}, include_str!({path:?})),")?;
    }
    out.push_str("];\n");

    fs::write(Path::new(&env::var("OUT_DIR")?).join("locales.rs"), out)?;
    Ok(())
}
