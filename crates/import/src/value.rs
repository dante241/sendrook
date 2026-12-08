//! Raw import bytes as a JSON value (JSON or YAML text).

use sendrook_model::{ModelError, from_yaml};

use crate::ImportError;

/// `bytes` (UTF-8, optional BOM) parsed as JSON when it starts with `{`/`[`, else as YAML.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "first caller lands with the format parsers")
)]
pub(crate) fn decode(bytes: &[u8]) -> Result<serde_json::Value, ImportError> {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let Some(first) = bytes.iter().find(|b| !b.is_ascii_whitespace()) else {
        return Err(ImportError::Empty);
    };
    if matches!(first, b'{' | b'[') {
        return serde_json::from_slice(bytes).map_err(|e| ImportError::Json {
            line: e.line(),
            column: e.column(),
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|e| {
        let (line, column) = line_column(&bytes[..e.valid_up_to()]);
        ImportError::Yaml { line, column }
    })?;
    from_yaml(text).map_err(|e| match e {
        ModelError::Yaml { line, column, .. } => ImportError::Yaml {
            line: usize::try_from(line).unwrap_or(usize::MAX),
            column: usize::try_from(column).unwrap_or(usize::MAX),
        },
        ModelError::Serialize(_) => ImportError::Yaml { line: 0, column: 0 },
    })
}

/// 1-based line/column of the byte right after `before`.
fn line_column(before: &[u8]) -> (usize, usize) {
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let column = before.len()
        - before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1)
        + 1;
    (line, column)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_and_yaml_decode_to_the_same_value() {
        let json = decode(b"\xEF\xBB\xBF {\"a\": [1, \"x\"]}").unwrap();
        let yaml = decode(b"a:\n  - 1\n  - x\n").unwrap();
        assert_eq!(json, yaml);
    }

    #[test]
    fn errors_carry_position() {
        assert_eq!(decode(b" \n\t"), Err(ImportError::Empty));
        assert_eq!(
            decode(b"{\n\"a\": 1,\n\"b\" 2}"),
            Err(ImportError::Json { line: 3, column: 5 })
        );
        assert!(matches!(
            decode(b"a: [1\nb: 2\n"),
            Err(ImportError::Yaml { line, .. }) if line > 0
        ));
        assert_eq!(
            decode(b"a: 1\nb: \xFF"),
            Err(ImportError::Yaml { line: 2, column: 4 })
        );
        let deep = vec![b'['; 10_000];
        assert!(matches!(decode(&deep), Err(ImportError::Json { .. })));
    }
}
