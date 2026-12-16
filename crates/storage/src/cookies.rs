//! Saved cookie jars, one JSON file per workspace.

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;

use sendrook_model::Id;

/// Where the persistent cookies of each workspace are kept.
pub trait CookieFiles: Send + Sync {
    /// The saved JSON of `ws`; absent or unreadable is `None`.
    fn load(&self, ws: Id) -> Option<String>;
    /// Replaces the saved JSON of `ws`.
    fn save(&self, ws: Id, json: &str) -> io::Result<()>;
    /// Deletes the saved jar of `ws`, returning its path and bytes so it can be put
    /// back; none saved is `None`.
    fn take(&self, ws: Id) -> io::Result<Option<(PathBuf, Vec<u8>)>>;
}

/// Jars stored as `<dir>/cookies/<ws>.json` (0600). Blocking IO.
pub struct DirCookieFiles {
    dir: PathBuf,
}

impl DirCookieFiles {
    /// Jars under the data folder `dir`.
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, ws: Id) -> PathBuf {
        self.dir.join("cookies").join(format!("{ws}.json"))
    }
}

impl CookieFiles for DirCookieFiles {
    fn load(&self, ws: Id) -> Option<String> {
        fs::read_to_string(self.file(ws)).ok()
    }

    /// Replaces the jar file through a 0600 temp file in the same directory.
    fn save(&self, ws: Id, json: &str) -> io::Result<()> {
        let path = self.file(ws);
        let dir = self.dir.join("cookies");
        fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!(".{ws}.json.tmp"));
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut f = options.open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        f.write_all(json.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &path)
    }

    fn take(&self, ws: Id) -> io::Result<Option<(PathBuf, Vec<u8>)>> {
        let path = self.file(ws);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        fs::remove_file(&path)?;
        Ok(Some((path, bytes)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws_id() -> Id {
        "01HZX3K9Q7M2V8N4P6R5T0W1YB".parse().unwrap()
    }

    fn files() -> (tempfile::TempDir, DirCookieFiles) {
        let tmp = tempfile::tempdir().unwrap();
        let files = DirCookieFiles::new(tmp.path().to_path_buf());
        (tmp, files)
    }

    #[test]
    fn save_then_load_round_trips_the_json() {
        let (_tmp, files) = files();
        let ws = ws_id();
        files.save(ws, r#"{"cookies":[1]}"#).unwrap();
        assert_eq!(files.load(ws).as_deref(), Some(r#"{"cookies":[1]}"#));
        files.save(ws, "{}").unwrap();
        assert_eq!(files.load(ws).as_deref(), Some("{}"));
    }

    #[test]
    fn load_of_a_missing_jar_is_none() {
        let (_tmp, files) = files();
        assert_eq!(files.load(ws_id()), None);
    }

    #[cfg(unix)]
    #[test]
    fn save_writes_cookies_ws_json_with_mode_0600() {
        use std::os::unix::fs::PermissionsExt;
        let (tmp, files) = files();
        let ws = ws_id();
        files.save(ws, "{}").unwrap();
        let dir = tmp.path().join("cookies");
        let mode = fs::metadata(dir.join(format!("{ws}.json")))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(!dir.join(format!(".{ws}.json.tmp")).exists());
    }

    #[test]
    fn take_returns_path_and_bytes_then_removes_the_file() {
        let (tmp, files) = files();
        let ws = ws_id();
        files.save(ws, "{}").unwrap();
        let path = tmp.path().join("cookies").join(format!("{ws}.json"));
        assert_eq!(
            files.take(ws).unwrap(),
            Some((path.clone(), b"{}".to_vec()))
        );
        assert!(!path.exists());
        assert_eq!(files.take(ws).unwrap(), None);
    }
}
