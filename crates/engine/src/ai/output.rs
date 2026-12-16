//! A reply split into text, code and artifact segments, and the check of each
//! artifact. Pure.

use sendrook_model::{AiArtifact, AiSegment};

/// Segments of reply `text`: fenced blocks by language, artifacts not yet checked.
pub fn parse(text: &str) -> Vec<AiSegment> {
    todo!()
}

/// Checks `seg` by its kind; each problem becomes an `ai.invalid_output` diagnostic.
pub fn check(seg: &mut AiArtifact) {
    todo!()
}

#[cfg(test)]
mod tests;
