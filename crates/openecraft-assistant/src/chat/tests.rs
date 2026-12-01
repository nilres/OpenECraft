use super::*;
use serde_json::json;

#[test]
fn a_message_keeps_its_blocks_as_json() {
    let m = Message {
        role: Role::Assistant,
        blocks: vec![
            Block::Opaque { wire: Wire::Anthropic, raw: json!({ "type": "thinking", "thinking": "", "signature": "s" }) },
            Block::Text { text: "Placing".into() },
            Block::ToolUse { id: "t1".into(), name: "place_symbol".into(), input: json!({ "page": "1" }) },
        ],
    };
    let back: Message = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    assert_eq!(back, m);
    assert_eq!(m.text(), "Placing");
    assert_eq!(m.tool_uses().count(), 1);
    assert!(!m.is_request());
    assert!(Message::user("Hi").is_request());
}

#[test]
fn long_results_are_cut() {
    assert_eq!(cut("abcdef".into(), 3), "abc\n[3 more characters left out]");
    assert_eq!(cut("abc".into(), 3), "abc");
    assert_eq!(result_text(&json!({ "x": 41.8f32 }), 100), "{\n  \"x\": 41.8\n}");
    assert_eq!(result_text(&Value::Null, 100), "Done.");
}
