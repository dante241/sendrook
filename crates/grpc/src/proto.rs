//! Compiles `.proto` files into a descriptor pool (pure CPU).

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;

use miette::Diagnostic;
use prost_reflect::DescriptorPool;
use protox::file::{
    ChainFileResolver, File, FileResolver, GoogleFileResolver, IncludeFileResolver,
};

use crate::error::GrpcError;

/// Compiles `files` (relative to `root`) with their imports and the well-known types.
/// Imports resolve against each file's directory, then `root`, then `import_paths`.
/// With `confine` (a canonical directory), an import naming `..` or an absolute path,
/// or a file that resolves (through symlinks too) outside `confine`, fails with
/// [`GrpcError::PathOutside`].
pub fn compile(
    root: &Path,
    files: &[PathBuf],
    import_paths: &[PathBuf],
    confine: Option<&Path>,
) -> Result<DescriptorPool, GrpcError> {
    let Some(first) = files.first() else {
        return Err(GrpcError::ProtoNotFound {
            file: String::new(),
        });
    };
    let mut paths = Vec::with_capacity(files.len());
    for file in files {
        let path = root.join(file);
        if !path.is_file() {
            return Err(GrpcError::ProtoNotFound {
                file: file.display().to_string(),
            });
        }
        paths.push(path);
    }
    let mut includes: Vec<PathBuf> = Vec::new();
    let mut seen = BTreeSet::new();
    let dirs = paths
        .iter()
        .filter_map(|p| p.parent().map(Path::to_path_buf));
    for dir in dirs
        .chain([root.to_path_buf()])
        .chain(import_paths.iter().cloned())
    {
        if seen.insert(dir.clone()) {
            includes.push(dir);
        }
    }
    let outside = Rc::new(RefCell::new(None));
    let mut compiler = match confine {
        None => {
            protox::Compiler::new(&includes).map_err(|e| invalid(root, &includes, first, &e))?
        }
        Some(confine) => {
            let mut chain = ChainFileResolver::new();
            chain.add(Confined {
                includes: includes.clone(),
                confine: confine.to_path_buf(),
                outside: Rc::clone(&outside),
            });
            chain.add(GoogleFileResolver::new());
            protox::Compiler::with_file_resolver(chain)
        }
    };
    let opened = compiler.open_files(&paths);
    if let Some(path) = outside.take() {
        return Err(GrpcError::PathOutside { path });
    }
    opened.map_err(|e| invalid(root, &includes, first, &e))?;
    Ok(compiler.descriptor_pool())
}

/// Resolves names against `includes` like protox's own resolver, but refuses any file
/// outside `confine`; the first refused path is kept in `outside`.
struct Confined {
    includes: Vec<PathBuf>,
    confine: PathBuf,
    outside: Rc<RefCell<Option<PathBuf>>>,
}

impl Confined {
    fn refuse(&self, path: PathBuf) -> protox::Error {
        let error = protox::Error::new(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("{} is outside the workspace", path.display()),
        ));
        self.outside.borrow_mut().get_or_insert(path);
        error
    }
}

impl FileResolver for Confined {
    fn resolve_path(&self, path: &Path) -> Option<String> {
        let resolvers = self.includes.iter().cloned().map(IncludeFileResolver::new);
        resolvers.into_iter().find_map(|r| r.resolve_path(path))
    }

    fn open_file(&self, name: &str) -> Result<File, protox::Error> {
        let named = Path::new(name);
        if named
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(self.refuse(named.to_path_buf()));
        }
        for include in &self.includes {
            let path = include.join(named);
            if !path.is_file() {
                continue;
            }
            let real = dunce::canonicalize(&path).map_err(protox::Error::new)?;
            if !real.starts_with(&self.confine) {
                return Err(self.refuse(path));
            }
            return File::open(name, &path);
        }
        Err(protox::Error::file_not_found(name))
    }
}

fn invalid(root: &Path, includes: &[PathBuf], first: &Path, err: &protox::Error) -> GrpcError {
    let file = match err.file() {
        Some(name) => display_name(root, includes, name),
        None => first.display().to_string(),
    };
    match position(err) {
        Some((line, column)) => GrpcError::ProtoInvalid {
            file,
            line,
            column,
            message: err.to_string(),
        },
        None if err.is_file_not_found() => GrpcError::ProtoNotFound { file },
        None => GrpcError::ProtoInvalid {
            file,
            line: 0,
            column: 0,
            message: err.to_string(),
        },
    }
}

/// Path of a compiled file name as the user wrote it: relative to `root` when inside it,
/// `/`-separated on every platform like any other workspace-relative path.
fn display_name(root: &Path, includes: &[PathBuf], name: &str) -> String {
    includes
        .iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .map(|path| {
            path.strip_prefix(root).map_or_else(
                |_| path.display().to_string(),
                |rel| rel.to_string_lossy().replace('\\', "/"),
            )
        })
        .unwrap_or_else(|| name.to_owned())
}

/// 1-based line and column of the first labelled span of a source error.
fn position(err: &protox::Error) -> Option<(u32, u32)> {
    let span = err.labels()?.next()?;
    let contents = err.source_code()?.read_span(span.inner(), 0, 0).ok()?;
    let line = u32::try_from(contents.line() + 1).ok()?;
    let column = u32::try_from(contents.column() + 1).ok()?;
    Some((line, column))
}

#[cfg(test)]
#[path = "proto/tests.rs"]
mod tests;
