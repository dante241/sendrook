//! JSON pointer → line/column in the spec text.

/// Positions of the keys of a spec text.
pub struct LineMap;

/// 1-based position of a key token; `end_*` is right after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

impl LineMap {
    pub fn new(_text: &str) -> LineMap {
        LineMap
    }

    /// Position of the key at `pointer` (the nearest existing ancestor when it is absent).
    pub fn position(&self, _pointer: &str) -> Position {
        Position {
            line: 1,
            column: 1,
            end_line: 1,
            end_column: 1,
        }
    }
}

#[cfg(test)]
mod tests;
