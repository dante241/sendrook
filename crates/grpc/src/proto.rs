//! Compiles `.proto` files into a descriptor pool (pure CPU).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use miette::Diagnostic;
use prost_reflect::DescriptorPool;

use crate::error::GrpcError;

/// Compiles `files` (relative to `root`) with their imports and the well-known types.
/// Imports resolve against each file's directory, then `root`, then `import_paths`.
pub fn compile(
    root: &Path,
    files: &[PathBuf],
    import_paths: &[PathBuf],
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
    let mut compiler =
        protox::Compiler::new(&includes).map_err(|e| invalid(root, &includes, first, &e))?;
    compiler
        .open_files(&paths)
        .map_err(|e| invalid(root, &includes, first, &e))?;
    Ok(compiler.descriptor_pool())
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

/// Path of a compiled file name as the user wrote it: relative to `root` when inside it.
fn display_name(root: &Path, includes: &[PathBuf], name: &str) -> String {
    includes
        .iter()
        .map(|dir| dir.join(name))
        .find(|path| path.is_file())
        .map(|path| {
            path.strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string()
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
