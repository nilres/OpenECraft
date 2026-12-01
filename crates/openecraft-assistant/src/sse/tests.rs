use super::*;

#[test]
fn events_split_across_pieces_are_put_together() {
    let mut p = Parser::default();
    let stream = "event: message_start\r\ndata: {\"a\":1}\r\n\r\n: ping\n\ndata: x\ndata: y\n\nevent: e\ndata: \u{e4}\n\n";
    let mut events = Vec::new();
    for piece in stream.as_bytes().chunks(3) {
        events.extend(p.push(piece));
    }
    events.extend(p.finish());
    assert_eq!(events.len(), 3);
    assert_eq!(events[0], Event { event: "message_start".into(), data: "{\"a\":1}".into() });
    assert_eq!(events[1].data, "x\ny");
    assert_eq!(events[2].data, "\u{e4}");
}

#[test]
fn a_stream_without_the_last_empty_line_ends_with_its_event() {
    let mut p = Parser::default();
    assert!(p.push(b"data: [DONE]").is_empty());
    assert_eq!(p.finish(), vec![Event { event: String::new(), data: "[DONE]".into() }]);
}
