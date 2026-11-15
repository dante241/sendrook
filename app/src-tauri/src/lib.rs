//! Sendrook desktop app: thin Tauri adapter over `sendrook-engine`.

/// Starts the desktop app with its single main window (declared in `tauri.conf.json`).
pub fn run() -> anyhow::Result<()> {
    tauri::Builder::default().run(tauri::generate_context!())?;
    Ok(())
}
