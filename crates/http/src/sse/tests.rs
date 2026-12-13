use super::{MAX_EVENT_BYTES, Parser, SseEvent};
use proptest::prelude::*;

/// Feeds the whole stream in one `push`, then `finish`.
fn parse_all(bytes: &[u8]) -> Vec<SseEvent> {
    let mut parser = Parser::new();
    let mut out = parser.push(bytes);
    out.extend(parser.finish());
    out
}

fn event(event: &str, data: &str, id: Option<&str>) -> SseEvent {
    SseEvent::Event {
        event: event.to_owned(),
        data: data.to_owned(),
        id: id.map(str::to_owned),
    }
}

fn event_data(item: &SseEvent) -> &str {
    match item {
        SseEvent::Event { data, .. } => data,
        other => panic!("expected an event, got {other:?}"),
    }
}

#[test]
fn ac09_a_bom_dropped_and_comment_space_stripped() {
    assert_eq!(
        parse_all("\u{FEFF}: keep-alive\r\n".as_bytes()),
        vec![SseEvent::Comment("keep-alive".to_owned())]
    );
}

#[test]
fn ac09_b_named_event_with_id_and_json_data() {
    let stream = "event: price\nid: 1\ndata: {\"symbol\":\"BTC\",\"value\":1}\n\n";
    assert_eq!(
        parse_all(stream.as_bytes()),
        vec![event(
            "price",
            "{\"symbol\":\"BTC\",\"value\":1}",
            Some("1")
        )]
    );
}

#[test]
fn ac09_c_cr_line_endings_join_data_with_lf_and_default_event_name() {
    assert_eq!(
        parse_all(b"id: 2\rdata: a\rdata: b\r\r"),
        vec![event("message", "a\nb", Some("2"))]
    );
}

#[test]
fn ac09_c_crlf_split_between_pushes_is_one_line_ending() {
    let mut parser = Parser::new();
    let mut out = parser.push(b"id: 2\r\ndata: a\r");
    out.extend(parser.push(b"\ndata: b\r\n\r\n"));
    out.extend(parser.finish());
    assert_eq!(out, vec![event("message", "a\nb", Some("2"))]);
}

#[test]
fn ac09_d_retry_digits_only() {
    assert_eq!(parse_all(b"retry: 200\r\n\r\n"), vec![SseEvent::Retry(200)]);
    assert_eq!(parse_all(b"retry: 2s\r\n\r\n"), Vec::<SseEvent>::new());
}

#[test]
fn ac09_d_id_with_nul_keeps_previous_id() {
    let mut parser = Parser::new();
    let out = parser.push(b"id: 1\ndata: x\n\nid: a\0b\ndata: y\n\n");
    let data: Vec<&str> = out.iter().map(event_data).collect();
    assert_eq!(data, vec!["x", "y"]);
    assert_eq!(parser.last_event_id(), Some("1"));
}

#[test]
fn ac09_d_exactly_one_leading_space_is_stripped() {
    let no_space = parse_all(b"data:x\n\n");
    assert_eq!(no_space.iter().map(event_data).collect::<Vec<_>>(), ["x"]);
    let two_spaces = parse_all(b"data:  x\n\n");
    assert_eq!(
        two_spaces.iter().map(event_data).collect::<Vec<_>>(),
        [" x"]
    );
}

#[test]
fn ac09_e_empty_data_does_not_dispatch() {
    assert_eq!(parse_all(b"data:\n\n"), Vec::<SseEvent>::new());
}

#[test]
fn an_endless_line_stops_the_parser_once_it_passes_the_cap() {
    let mut parser = Parser::new();
    let mut line = b"data: ".to_vec();
    line.resize(MAX_EVENT_BYTES, b'a');
    assert_eq!(parser.push(&line), Vec::<SseEvent>::new());
    assert_eq!(
        parser.push(b"aa\n\n"),
        [SseEvent::TooLarge(MAX_EVENT_BYTES as u64 + 1)]
    );
    assert_eq!(parser.push(b"data: x\n\n"), Vec::<SseEvent>::new());
}

#[test]
fn data_lines_that_never_dispatch_stop_the_parser_at_the_cap() {
    let mut parser = Parser::new();
    let line = format!("data: {}\n", "a".repeat(1023));
    let lines = line.repeat(MAX_EVENT_BYTES / 1024 + 1);
    let out = parser.push(lines.as_bytes());
    assert!(
        matches!(out.as_slice(), [SseEvent::TooLarge(n)] if *n > MAX_EVENT_BYTES as u64),
        "{out:?}"
    );
}

#[test]
fn a_resumed_stream_keeps_the_last_id_until_an_empty_id_clears_it() {
    let mut parser = Parser::resuming(Some("2".into()));
    assert_eq!(
        parser.push(b"data: a\n\n"),
        [event("message", "a", Some("2"))]
    );
    assert_eq!(parser.last_event_id(), Some("2"));
    assert_eq!(
        parser.push(b"id:\ndata: b\n\n"),
        [event("message", "b", None)]
    );
    assert_eq!(parser.last_event_id(), None);
}

#[test]
fn ac09_e_unterminated_event_at_eof_is_dropped() {
    let mut parser = Parser::new();
    assert_eq!(parser.push(b"data: tail\n"), Vec::<SseEvent>::new());
    assert_eq!(parser.finish(), Vec::<SseEvent>::new());
}

/// Pieces that combine into streams exercising every field, the BOM and all
/// three line endings.
const PIECES: &[&str] = &[
    "\u{FEFF}",
    "\r",
    "\n",
    "\r\n",
    "data: a",
    "data:b",
    "data:  c",
    "data",
    "event: price",
    "id: 7",
    "id: a\0b",
    "id",
    ": keep-alive",
    "retry: 300",
    "retry: 2s",
    "x",
    " ",
    ":",
];

fn stream() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(prop::sample::select(PIECES), 0..40)
        .prop_map(|pieces| pieces.concat().into_bytes())
}

fn stream_and_cuts() -> impl Strategy<Value = (Vec<u8>, Vec<usize>)> {
    stream().prop_flat_map(|bytes| {
        let len = bytes.len();
        (
            Just(bytes),
            prop::collection::vec(0..=len, 0..12).prop_map(|mut cuts| {
                cuts.sort_unstable();
                cuts
            }),
        )
    })
}

proptest! {
    #[test]
    fn ac09_f_any_chunking_yields_the_same_events((bytes, cuts) in stream_and_cuts()) {
        let mut whole = Parser::new();
        let mut expected = whole.push(&bytes);
        let expected_id = whole.last_event_id().map(str::to_owned);
        expected.extend(whole.finish());

        let mut chunked = Parser::new();
        let mut got = Vec::new();
        let mut start = 0;
        for cut in cuts.into_iter().chain(std::iter::once(bytes.len())) {
            got.extend(chunked.push(&bytes[start..cut]));
            start = cut;
        }
        let got_id = chunked.last_event_id().map(str::to_owned);
        got.extend(chunked.finish());

        prop_assert_eq!(got, expected);
        prop_assert_eq!(got_id, expected_id);
    }

    #[test]
    fn ac09_f_every_single_cut_matches_one_push(bytes in stream()) {
        let expected = parse_all(&bytes);
        for cut in 0..=bytes.len() {
            let mut parser = Parser::new();
            let mut got = parser.push(&bytes[..cut]);
            got.extend(parser.push(&bytes[cut..]));
            got.extend(parser.finish());
            prop_assert_eq!(&got, &expected, "cut at {}", cut);
        }
    }
}
