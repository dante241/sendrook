//! Network permission globs.

/// Whether `url` (http/https) has a host matched by one of `globs`.
pub fn host_allowed(globs: &[String], url: &str) -> bool {
    todo!("host_allowed({globs:?}, {url})")
}

/// Whether `glob` is an acceptable network permission.
pub fn glob_valid(glob: &str) -> bool {
    todo!("glob_valid({glob})")
}

#[cfg(test)]
mod tests;
