use super::*;
use crate::chat::Wire;
use crate::host::ToolInfo;
use openecraft_api::Effect;

#[test]
fn tool_results_are_messages_of_their_own() {
    let tools = [ToolInfo { name: "check".into(), help: "Checks".into(), params: vec![], effect: Effect::Read, open_world: false }];
    let messages = [
        Message::user("Check it"),
        Message {
            role: Role::Assistant,
            blocks: vec![Block::Opaque { wire: Wire::Anthropic, raw: json!({}) }, Block::ToolUse { id: "c1".into(), name: "check".into(), input: json!({ "a": 1 }) }],
        },
        Message { role: Role::User, blocks: vec![Block::ToolResult { id: "c1".into(), content: "no errors".into(), is_error: false }] },
    ];
    let b = body(&Request { model: "gpt", system: "Sys", tools: &tools, messages: &messages });
    let m = b["messages"].as_array().unwrap();
    assert_eq!(m.len(), 4);
    assert_eq!(m[0]["role"], "system");
    assert_eq!(m[2]["content"], Value::Null);
    assert_eq!(m[2]["tool_calls"][0]["function"]["arguments"], "{\"a\":1}");
    assert_eq!((m[3]["role"].as_str(), m[3]["tool_call_id"].as_str()), (Some("tool"), Some("c1")));
    assert_eq!(b["tools"][0]["function"]["parameters"]["type"], "object");
}

#[test]
fn a_streamed_answer_with_tool_calls_is_put_together() {
    let mut s = Stream::default();
    for chunk in [
        json!({ "choices": [{ "delta": { "content": "Let me " } }] }),
        json!({ "choices": [{ "delta": { "content": "look." } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "id": "c1", "function": { "name": "get_page", "arguments": "{\"page\"" } }] } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 0, "function": { "arguments": ": \"2\"}" } }] } }] }),
        json!({ "choices": [{ "delta": { "tool_calls": [{ "index": 1, "function": { "name": "check", "arguments": {} } }] } }] }),
        json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
    ] {
        s.event(&chunk.to_string()).unwrap();
    }
    s.event("[DONE]").unwrap();
    assert!(s.done);
    assert_eq!(s.calling(), vec!["get_page".to_string(), "check".to_string()]);
    let reply = s.finish();
    assert_eq!(reply.stop, Stop::Tools);
    assert_eq!(reply.blocks[0], Block::Text { text: "Let me look.".into() });
    assert_eq!(reply.blocks[1], Block::ToolUse { id: "c1".into(), name: "get_page".into(), input: json!({ "page": "2" }) });
    assert_eq!(reply.blocks[2], Block::ToolUse { id: "call_1".into(), name: "check".into(), input: json!({}) });
}

#[test]
fn errors_in_the_stream_are_errors() {
    let mut s = Stream::default();
    assert!(s.event(&json!({ "error": { "message": "model not found" } }).to_string()).unwrap_err().contains("model not found"));
    let mut s = Stream::default();
    s.event(&json!({ "choices": [{ "delta": { "content": "Hi" }, "finish_reason": "length" }] }).to_string()).unwrap();
    assert_eq!(s.finish().stop, Stop::Length);
}
