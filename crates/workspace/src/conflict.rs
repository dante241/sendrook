//! Git conflict markers in workspace files.

/// The text with every git conflict block replaced by its "ours" side: the
/// lines between `<<<<<<< ` and the diff3 base line (`||||||| `) or `=======`.
/// Lines outside blocks are kept. `None` when the text has no complete block.
pub fn ours(text: &str) -> Option<String> {
    #[derive(PartialEq)]
    enum At {
        Outside,
        Ours,
        Base,
        Theirs,
    }
    let mut at = At::Outside;
    let mut blocks = 0;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        at = match at {
            At::Outside if bare.starts_with("<<<<<<< ") => At::Ours,
            At::Ours if bare.starts_with("||||||| ") => At::Base,
            At::Ours | At::Base if bare == "=======" => At::Theirs,
            At::Theirs if bare.starts_with(">>>>>>> ") => {
                blocks += 1;
                At::Outside
            }
            At::Outside | At::Ours => {
                out.push_str(line);
                at
            }
            other => other,
        };
    }
    (blocks > 0 && at == At::Outside).then_some(out)
}

#[cfg(test)]
mod tests;
