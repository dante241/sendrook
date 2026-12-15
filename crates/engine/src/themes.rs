//! Colour themes: the built-in themes, the per-machine theme store
//! (`<settings dir>/themes/`), themes registered by plugins and the theme in use.

mod parse;

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, PoisonError, RwLock};

use sendrook_model::{
    ActiveTheme, Diagnostic, THEME_SCHEMA, Theme, ThemeCatalog, ThemeDef, ThemeInfo, ThemePreview,
    ThemeRemoved, ThemeSource, ThemeSwatch, ThemeVariant,
};
use sendrook_workspace::{TrashBin, WorkspaceError, slugify, write_atomic};

pub use parse::{normalized_json, parse_theme};

use crate::{Engine, EngineError};

/// Colour keys a theme variant may set (token names without `--`).
pub const THEME_COLOR_KEYS: &[&str] = &[
    "bg",
    "bg-2",
    "bg-3",
    "bg-sheet",
    "bg-elev",
    "bg-sidebar",
    "bg-toolbar",
    "bg-menu",
    "card",
    "fg",
    "fg-2",
    "fg-3",
    "fg-ph",
    "sep",
    "accent",
    "link",
    "ok",
    "warn",
    "err",
    "m-get",
    "m-post",
    "m-put",
    "m-patch",
    "m-del",
    "m-other",
    "c-key",
    "c-str",
    "c-num",
    "c-kw",
    "c-dim",
];
/// Font keys a theme variant may set.
pub const THEME_FONT_KEYS: &[&str] = &["ui", "mono"];
/// Largest theme file read.
pub const THEME_FILE_LIMIT: u64 = 65_536;
pub const THEME_FILE_EXT: &str = ".sendrook-theme.json";
/// Folder of installed theme files, under the settings folder.
pub const THEMES_DIR: &str = "themes";
pub const BUILTIN_DEFAULT: &str = "builtin:sendrook-default";
pub const BUILTIN_NORD: &str = "builtin:nord";
/// Id prefix of themes registered from outside the store (plugins).
pub const EXTERNAL_PREFIX: &str = "plugin:";

/// Theme state shared by every engine of the process: the theme in use with the
/// `color_theme` value it was resolved from (`None` once the themes changed), and the
/// themes registered from outside, in registration order.
pub(crate) struct ThemeRegistry {
    active: RwLock<Option<(Option<String>, ActiveTheme)>>,
    external: RwLock<Vec<Entry>>,
}

impl ThemeRegistry {
    /// Registers theme `id` (`plugin:…`) from `bytes`, replacing one of the same id;
    /// for callers without an engine (plugin load at start).
    #[expect(
        dead_code,
        reason = "plugin load registers themes of enabled plugins (M11B T8)"
    )]
    pub(crate) fn register_external_sync(
        &self,
        id: &str,
        source: ThemeSource,
        bytes: &[u8],
    ) -> Result<(), EngineError> {
        self.register(id, source, bytes).map(drop)
    }

    /// Drops registered theme `id`; whether it was registered.
    pub(crate) fn unregister_external_sync(&self, id: &str) -> bool {
        let removed = {
            let mut external = self
                .external
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let before = external.len();
            external.retain(|e| e.info.id != id);
            external.len() != before
        };
        if removed {
            self.forget_active();
        }
        removed
    }

    /// Registers theme `id` and gives the parse warnings.
    fn register(
        &self,
        id: &str,
        source: ThemeSource,
        bytes: &[u8],
    ) -> Result<Vec<Diagnostic>, EngineError> {
        if !id.starts_with(EXTERNAL_PREFIX) {
            return Err(EngineError::ColorThemeNotFound { id: id.to_owned() });
        }
        let (def, warnings) = parse_theme(bytes)?;
        let entry = Entry::new(id.to_owned(), source, def);
        {
            let mut external = self
                .external
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            match external.iter_mut().find(|e| e.info.id == id) {
                Some(old) => *old = entry,
                None => external.push(entry),
            }
        }
        self.forget_active();
        Ok(warnings)
    }

    /// Makes the next `active_theme` resolve the setting again.
    fn forget_active(&self) {
        *self.active.write().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl Default for ThemeRegistry {
    fn default() -> Self {
        ThemeRegistry {
            active: RwLock::new(Some((None, default_active()))),
            external: RwLock::default(),
        }
    }
}

/// A theme of the catalog with its definition.
#[derive(Clone)]
struct Entry {
    info: ThemeInfo,
    def: ThemeDef,
}

impl Entry {
    fn new(id: String, source: ThemeSource, def: ThemeDef) -> Entry {
        // The swatch shows the dark variant of a dark-only theme, else the light one.
        let shown = def.light.as_ref().or(def.dark.as_ref());
        let color = |key: &str| shown.and_then(|v| v.colors.get(key).cloned());
        let swatch = if id == BUILTIN_DEFAULT {
            ThemeSwatch {
                side: Some("#e6e6ea".to_owned()),
                main: Some("#ffffff".to_owned()),
            }
        } else {
            ThemeSwatch {
                side: color("bg-sidebar"),
                main: color("bg"),
            }
        };
        Entry {
            info: ThemeInfo {
                id,
                name: def.name.clone(),
                author: def.author.clone(),
                source,
                light: def.light.is_some(),
                dark: def.dark.is_some(),
                swatch,
            },
            def,
        }
    }

    fn into_active(self) -> ActiveTheme {
        let forced = match (&self.def.light, &self.def.dark) {
            (None, Some(_)) => Some(Theme::Dark),
            (Some(_), None) => Some(Theme::Light),
            _ => None,
        };
        ActiveTheme {
            info: self.info,
            def: self.def,
            forced,
        }
    }

    fn is_file(&self) -> bool {
        matches!(self.info.source, ThemeSource::File { .. })
    }
}

/// Sendrook Default and Nord, in that order.
fn builtins() -> &'static [Entry] {
    static BUILTINS: LazyLock<Vec<Entry>> = LazyLock::new(|| {
        [
            (
                BUILTIN_DEFAULT,
                include_str!("themes/builtin/sendrook-default.sendrook-theme.json"),
            ),
            (
                BUILTIN_NORD,
                include_str!("themes/builtin/nord.sendrook-theme.json"),
            ),
        ]
        .into_iter()
        // The built-in files ship with the build and always parse.
        .filter_map(|(id, text)| {
            let (def, _) = parse_theme(text.as_bytes()).ok()?;
            Some(Entry::new(id.to_owned(), ThemeSource::Builtin, def))
        })
        .collect()
    });
    &BUILTINS
}

fn io_err(path: &Path, source: io::Error) -> EngineError {
    WorkspaceError::Io {
        path: path.to_path_buf(),
        source,
    }
    .into()
}

/// The bytes of `path`, read up to one byte past the theme file limit.
fn read_limited(path: &Path) -> Result<Vec<u8>, EngineError> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(THEME_FILE_LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| io_err(path, e))?;
    Ok(bytes)
}

/// The theme files of store `dir` sorted by name (any case), and a
/// `color_theme.file_skipped` warning per file that is not a valid theme. Blocking.
fn scan_store(dir: &Path) -> Result<(Vec<Entry>, Vec<Diagnostic>), EngineError> {
    let items = match fs::read_dir(dir) {
        Ok(items) => items,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((vec![], vec![])),
        Err(e) => return Err(io_err(dir, e)),
    };
    let mut entries = Vec::new();
    let mut warnings = Vec::new();
    for item in items {
        let path = item.map_err(|e| io_err(dir, e))?.path();
        let Some(file) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(slug) = file.strip_suffix(THEME_FILE_EXT) else {
            continue;
        };
        if slug.is_empty() || slug.starts_with('.') || !path.is_file() {
            continue;
        }
        match read_limited(&path).and_then(|bytes| parse_theme(&bytes)) {
            Ok((def, _)) => {
                let source = ThemeSource::File {
                    file: file.to_owned(),
                };
                entries.push(Entry::new(format!("file:{slug}"), source, def));
            }
            Err(e) => warnings.push(
                Diagnostic::new(
                    "color_theme.file_skipped",
                    format!("{file}: not a valid theme file ({e}); skipped"),
                )
                .arg("file", file),
            ),
        }
    }
    entries.sort_by(|a, b| {
        let key = |e: &Entry| (e.info.name.to_lowercase(), e.info.id.clone());
        key(a).cmp(&key(b))
    });
    warnings.sort_by(|a, b| a.args.cmp(&b.args));
    Ok((entries, warnings))
}

/// Every theme in catalog order (built-in, store `dir`, `external`) and the store's
/// warnings. Blocking.
fn scan(
    dir: Option<&Path>,
    external: Vec<Entry>,
) -> Result<(Vec<Entry>, Vec<Diagnostic>), EngineError> {
    let (files, warnings) = match dir {
        Some(dir) => scan_store(dir)?,
        None => (vec![], vec![]),
    };
    let mut all = builtins().to_vec();
    all.extend(files);
    all.extend(external);
    Ok((all, warnings))
}

/// Where a theme named `name` goes in store `dir` holding `all`.
struct Plan {
    name: String,
    slug: String,
    /// The file theme of the same name (any case).
    replaces: Option<String>,
}

/// A name taken by a built-in or file theme (any case) becomes `<name> (n)`, with a
/// slug free in the store; with `replace`, a file theme of the same name is overwritten
/// instead (built-in themes never are).
fn plan(all: &[Entry], dir: Option<&Path>, name: &str, replace: bool) -> Plan {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let same_file = all.iter().find(|e| e.is_file() && same(&e.info.name, name));
    let replaces = same_file.map(|e| e.info.id.clone());
    if let (true, Some(e)) = (replace, same_file) {
        let slug = e.info.id.trim_start_matches("file:").to_owned();
        return Plan {
            name: name.to_owned(),
            slug,
            replaces,
        };
    }
    let taken = |n: &str| {
        all.iter()
            .any(|e| !matches!(e.info.source, ThemeSource::Plugin { .. }) && same(&e.info.name, n))
    };
    let mut unique = name.to_owned();
    for n in 2.. {
        if !taken(&unique) {
            break;
        }
        unique = format!("{name} ({n})");
    }
    let used = |slug: &str| {
        all.iter()
            .any(|e| same(&e.info.id, &format!("file:{slug}")))
            || dir.is_some_and(|d| {
                d.join(format!("{slug}{THEME_FILE_EXT}"))
                    .symlink_metadata()
                    .is_ok()
            })
    };
    let base = slugify(&unique);
    let mut slug = base.clone();
    for n in 2.. {
        if !used(&slug) {
            break;
        }
        slug = format!("{base}-{n}");
    }
    Plan {
        name: unique,
        slug,
        replaces,
    }
}

/// Hands `path` to `bin`; without a bin, or when it fails, deletes the file with a
/// `workspace.trash_unavailable` warning. Blocking.
fn trash_file(path: &Path, bin: Option<&dyn TrashBin>) -> Result<Vec<Diagnostic>, EngineError> {
    let cause = match bin.map(|b| b.trash(&[path.to_path_buf()])) {
        Some(Ok(())) => return Ok(vec![]),
        Some(Err(e)) => e.to_string(),
        None => "no Trash".to_owned(),
    };
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(io_err(path, e)),
        _ => {}
    }
    Ok(vec![
        Diagnostic::new(
            "workspace.trash_unavailable",
            format!(
                "{}: the Trash is unavailable ({cause}); the file was deleted",
                path.display()
            ),
        )
        .arg("path", path.display().to_string()),
    ])
}

impl Engine {
    /// Every installed theme (built-in, store, registered), read again from the store.
    pub async fn themes(&self) -> Result<ThemeCatalog, EngineError> {
        let (dir, external) = (self.theme_store(), self.external_themes());
        let (all, mut warnings) = self
            .blocking(move || scan(dir.as_deref(), external))
            .await??;
        let (active, missing) = self.settle_theme(&all);
        warnings.extend(missing);
        Ok(ThemeCatalog {
            themes: all.into_iter().map(|e| e.info).collect(),
            active,
            warnings,
        })
    }

    /// The theme in use.
    pub fn active_theme(&self) -> ActiveTheme {
        let id = self.shared.user_settings().color_theme;
        if let Some((key, active)) = &*self
            .shared
            .themes
            .active
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            && *key == id
        {
            return active.clone();
        }
        // A store that does not read leaves the built-in and registered themes.
        let all = match scan(self.theme_store().as_deref(), self.external_themes()) {
            Ok((all, _)) => all,
            Err(_) => scan(None, self.external_themes()).map_or_else(|_| vec![], |(all, _)| all),
        };
        self.settle_theme(&all).0
    }

    /// The mode windows show: the `theme` setting, unless the theme in use has a
    /// single variant.
    pub fn effective_mode(&self) -> Theme {
        sendrook_model::effective_mode(self.shared.user_settings().theme, &self.active_theme().def)
    }

    /// The theme file at `path`, read without installing it.
    pub async fn theme_preview(&self, path: PathBuf) -> Result<ThemePreview, EngineError> {
        let (dir, external) = (self.theme_store(), self.external_themes());
        self.blocking(move || {
            let (mut def, warnings) = parse_theme(&read_limited(&path)?)?;
            let (all, _) = scan(dir.as_deref(), external)?;
            let plan = plan(&all, dir.as_deref(), &def.name, false);
            def.name = plan.name;
            let file = format!("{}{THEME_FILE_EXT}", plan.slug);
            let entry = Entry::new(
                format!("file:{}", plan.slug),
                ThemeSource::File { file },
                def,
            );
            Ok(ThemePreview {
                info: entry.info,
                def: entry.def,
                warnings,
                replaces: plan.replaces,
            })
        })
        .await?
    }

    /// Installs the theme file at `path` into the store; `replace` overwrites the
    /// installed theme with the same name.
    pub async fn theme_install(
        &self,
        path: PathBuf,
        replace: bool,
    ) -> Result<ThemeInfo, EngineError> {
        let dir = self.theme_store().ok_or(EngineError::ColorThemeNoStore)?;
        let external = self.external_themes();
        let info = self
            .blocking(move || {
                let (mut def, _) = parse_theme(&read_limited(&path)?)?;
                let (all, _) = scan(Some(&dir), external)?;
                let plan = plan(&all, Some(&dir), &def.name, replace);
                def.name = plan.name;
                let file = format!("{}{THEME_FILE_EXT}", plan.slug);
                fs::create_dir_all(&dir).map_err(|e| io_err(&dir, e))?;
                write_atomic(&dir.join(&file), normalized_json(&def).as_bytes())?;
                let source = ThemeSource::File { file };
                Ok::<_, EngineError>(Entry::new(format!("file:{}", plan.slug), source, def).info)
            })
            .await??;
        self.forget_active_theme();
        Ok(info)
    }

    /// Moves the installed theme `id` to the trash.
    pub async fn theme_remove(&self, id: &str) -> Result<ThemeRemoved, EngineError> {
        if builtins().iter().any(|e| e.info.id == id) {
            return Err(EngineError::ColorThemeBuiltinReadonly { id: id.to_owned() });
        }
        let not_found = || EngineError::ColorThemeNotFound { id: id.to_owned() };
        let dir = self.theme_store().ok_or_else(not_found)?;
        let file = {
            let dir = dir.clone();
            let (all, _) = self.blocking(move || scan_store(&dir)).await??;
            match all
                .into_iter()
                .find(|e| e.info.id == id)
                .map(|e| e.info.source)
            {
                Some(ThemeSource::File { file }) => file,
                _ => return Err(not_found()),
            }
        };
        let bin = self
            .shared
            .trash
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let path = dir.join(file);
        let warnings = self
            .blocking(move || trash_file(&path, bin.as_deref()))
            .await??;
        self.forget_active_theme();
        let snapshot = self.user_settings_snapshot();
        let settings = if snapshot.settings.color_theme.as_deref() == Some(id) {
            let mut settings = snapshot.settings;
            settings.color_theme = None;
            Some(self.set_user_settings_checked(settings, snapshot.revision)?)
        } else {
            None
        };
        Ok(ThemeRemoved { warnings, settings })
    }

    /// Writes theme `id` as normalized JSON to `path`.
    pub async fn theme_export(&self, id: &str, path: PathBuf) -> Result<(), EngineError> {
        let (dir, external) = (self.theme_store(), self.external_themes());
        let id = id.to_owned();
        self.blocking(move || {
            let (all, _) = scan(dir.as_deref(), external)?;
            let Some(entry) = all.iter().find(|e| e.info.id == id) else {
                return Err(EngineError::ColorThemeNotFound { id });
            };
            Ok(write_atomic(&path, normalized_json(&entry.def).as_bytes())?)
        })
        .await?
    }

    /// Registers theme `id` (`plugin:…`) from `bytes`.
    pub async fn register_external_theme(
        &self,
        id: &str,
        source: ThemeSource,
        bytes: &[u8],
    ) -> Result<Vec<Diagnostic>, EngineError> {
        self.shared.themes.register(id, source, bytes)
    }

    /// Drops registered theme `id`; whether it was registered.
    pub fn unregister_external_theme(&self, id: &str) -> bool {
        self.shared.themes.unregister_external_sync(id)
    }

    /// The theme store folder; `None` when the settings stay in memory.
    fn theme_store(&self) -> Option<PathBuf> {
        self.shared
            .options
            .settings_dir()
            .map(|d| d.join(THEMES_DIR))
    }

    fn external_themes(&self) -> Vec<Entry> {
        self.shared
            .themes
            .external
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Makes the next `active_theme` resolve the setting again.
    fn forget_active_theme(&self) {
        self.shared.themes.forget_active();
    }

    /// Resolves the `color_theme` setting among `all` and caches the result: a setting
    /// naming no theme gives Sendrook Default and a `color_theme.missing` warning.
    fn settle_theme(&self, all: &[Entry]) -> (ActiveTheme, Option<Diagnostic>) {
        let id = self.shared.user_settings().color_theme;
        let wanted = id.as_deref().unwrap_or(BUILTIN_DEFAULT);
        let found = all.iter().find(|e| e.info.id == wanted);
        let active = found
            .or_else(|| builtins().first())
            .cloned()
            .map_or_else(default_active, Entry::into_active);
        let missing = found.is_none().then(|| {
            Diagnostic::new(
                "color_theme.missing",
                format!("theme {wanted} is not installed; Sendrook Default is used"),
            )
            .arg("id", wanted)
        });
        *self
            .shared
            .themes
            .active
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some((id, active.clone()));
        (active, missing)
    }
}

/// Sendrook Default: both variants empty (the app's own tokens), fixed swatch.
fn default_active() -> ActiveTheme {
    let name = "Sendrook Default".to_owned();
    ActiveTheme {
        info: ThemeInfo {
            id: BUILTIN_DEFAULT.to_owned(),
            name: name.clone(),
            author: None,
            source: ThemeSource::Builtin,
            light: true,
            dark: true,
            swatch: ThemeSwatch {
                side: Some("#e6e6ea".to_owned()),
                main: Some("#ffffff".to_owned()),
            },
        },
        def: ThemeDef {
            schema: THEME_SCHEMA.to_owned(),
            name,
            author: None,
            light: Some(ThemeVariant::default()),
            dark: Some(ThemeVariant::default()),
        },
        forced: None,
    }
}
