//! JSON pointer → line/column in the spec text.

use std::collections::HashMap;

use granit_parser::{Event, Parser, Span};

/// Positions of the keys of a spec text.
pub struct LineMap {
    /// Pointer → key token of a map member, node start of a sequence element or the root.
    at: HashMap<String, Position>,
    /// Pointer of an alias node → pointer of its anchored node.
    aliases: HashMap<String, String>,
    /// Pointer of a map → anchored maps merged into it with `<<`.
    merges: HashMap<String, Vec<String>>,
}

/// 1-based position of a key token; `end_*` is right after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
}

enum Frame {
    /// `key` is the pending member key; `None` means the next node is a key.
    Map {
        ptr: String,
        key: Option<String>,
    },
    Seq {
        ptr: String,
        next: usize,
    },
}

impl Position {
    const START: Position = Position {
        line: 1,
        column: 1,
        end_line: 1,
        end_column: 1,
    };

    fn of(span: &Span) -> Position {
        let n = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
        Position {
            line: n(span.start.line()),
            column: n(span.start.col() + 1),
            end_line: n(span.end.line()),
            end_column: n(span.end.col() + 1),
        }
    }
}

fn escape(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// Pointer of the next node in the innermost collection, or `None` when it is a map key.
/// Advances the collection past that node.
fn slot(stack: &mut [Frame]) -> Option<String> {
    match stack.last_mut()? {
        Frame::Map { ptr, key } => key.take().map(|k| format!("{ptr}/{}", escape(&k))),
        Frame::Seq { ptr, next } => {
            let p = format!("{ptr}/{next}");
            *next += 1;
            Some(p)
        }
    }
}

impl LineMap {
    /// Reads the YAML/JSON events of `text`; a syntax error ends the map where it occurs.
    pub fn new(text: &str) -> LineMap {
        let mut map = LineMap {
            at: HashMap::new(),
            aliases: HashMap::new(),
            merges: HashMap::new(),
        };
        let mut anchors: HashMap<usize, String> = HashMap::new();
        let mut stack: Vec<Frame> = Vec::new();
        for next in Parser::new_from_str(text) {
            let Ok((event, span)) = next else { break };
            match event {
                Event::Scalar(value, _, anchor, _) => {
                    if let Some(Frame::Map {
                        ptr,
                        key: key @ None,
                    }) = stack.last_mut()
                    {
                        map.at
                            .insert(format!("{ptr}/{}", escape(&value)), Position::of(&span));
                        *key = Some(value.into_owned());
                    } else if let Some(p) = map.node(&mut stack, &span)
                        && anchor != 0
                    {
                        anchors.insert(anchor, p);
                    }
                }
                Event::MappingStart(_, anchor, _) | Event::SequenceStart(_, anchor, _) => {
                    let p = if stack.is_empty() {
                        map.at.insert(String::new(), Position::of(&span));
                        String::new()
                    } else {
                        map.node(&mut stack, &span).unwrap_or_default()
                    };
                    if anchor != 0 {
                        anchors.insert(anchor, p.clone());
                    }
                    stack.push(match event {
                        Event::MappingStart(..) => Frame::Map { ptr: p, key: None },
                        _ => Frame::Seq { ptr: p, next: 0 },
                    });
                }
                Event::MappingEnd | Event::SequenceEnd => {
                    stack.pop();
                }
                Event::Alias(id) => {
                    let Some(p) = map.node(&mut stack, &span) else {
                        continue;
                    };
                    let Some(target) = anchors.get(&id) else {
                        continue;
                    };
                    // `<<: *a` or `<<: [*a, *b]` merges the anchored map into the parent map.
                    let parent = p.rsplit_once('/').map(|(head, _)| head);
                    let merged_into = match parent {
                        Some(head) if p.ends_with("/<<") => Some(head),
                        Some(head) => head.strip_suffix("/<<"),
                        None => None,
                    };
                    if let Some(into) = merged_into {
                        map.merges
                            .entry(into.to_owned())
                            .or_default()
                            .push(target.clone());
                    }
                    map.aliases.insert(p, target.clone());
                }
                _ => {}
            }
        }
        map
    }

    /// Records the node start of a sequence element; returns the pointer of the node.
    fn node(&mut self, stack: &mut [Frame], span: &Span) -> Option<String> {
        let in_seq = matches!(stack.last(), Some(Frame::Seq { .. }));
        let p = slot(stack)?;
        if in_seq {
            self.at.insert(p.clone(), Position::of(span));
        }
        Some(p)
    }

    /// Position of the key at `pointer` (the nearest existing ancestor when it is absent).
    pub fn position(&self, pointer: &str) -> Position {
        let mut p = pointer.to_owned();
        // Each alias rewrite moves into an anchored node defined earlier, so this ends;
        // the bound only guards against a malformed alias chain.
        for _ in 0..64 {
            if let Some(at) = self.at.get(&p) {
                return *at;
            }
            if let Some(r) = self.through_alias(&p) {
                p = r;
                continue;
            }
            let Some((parent, _)) = p.rsplit_once('/') else {
                break;
            };
            if self.is_merged(parent, &p[parent.len()..])
                && let Some(at) = self.at.get(&format!("{parent}/<<"))
            {
                return *at;
            }
            p.truncate(parent.len());
        }
        self.at.get("").copied().unwrap_or(Position::START)
    }

    /// `pointer` with its deepest alias prefix replaced by the anchored pointer.
    fn through_alias(&self, pointer: &str) -> Option<String> {
        let mut cut = pointer;
        while let Some((head, _)) = cut.rsplit_once('/') {
            cut = head;
            if let Some(target) = self.aliases.get(cut) {
                return Some(format!("{target}{}", &pointer[cut.len()..]));
            }
        }
        None
    }

    /// Whether member `rest` (`/key`) of map `parent` comes from a `<<` merge.
    fn is_merged(&self, parent: &str, rest: &str) -> bool {
        self.merges.get(parent).is_some_and(|anchors| {
            anchors
                .iter()
                .any(|a| self.at.contains_key(&format!("{a}{rest}")))
        })
    }
}

#[cfg(test)]
mod tests;
