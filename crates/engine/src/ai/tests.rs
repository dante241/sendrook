//! Unit tests of the reply decoder.
//!
//! Clause map:
//! - AC-07.a: an Ollama reply whose last NDJSON line has no trailing newline still
//!   yields that line's chunk at the end of the stream

use super::Decoder;
use super::wire::AiChunk;
use sendrook_model::AiProvider;

#[test]
fn ac07_a_ollama_last_line_without_newline_is_decoded_at_the_end() {
    let mut decoder = Decoder::new(AiProvider::Ollama);
    let chunks = decoder
        .push(b"{\"message\":{\"content\":\"Hel\"}}\n{\"message\":{\"content\":\"lo\"}}")
        .unwrap();
    assert_eq!(chunks, [AiChunk::Delta("Hel".into())]);
    assert_eq!(decoder.finish(), Some(AiChunk::Delta("lo".into())));
}
