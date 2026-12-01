use super::*;
use crate::host::ToolInfo;
use openecraft_api::Effect;

fn stream(events: &[(&str, Value)]) -> Stream {
    let mut s = Stream::default();
    for (name, data) in events {
        s.event(name, &data.to_string()).unwrap();
    }
    s
}

#[test]
fn the_body_caches_tools_and_instructions_and_skips_other_formats() {
    let tools = [ToolInfo { name: "check".into(), help: "Checks".into(), params: vec![], effect: Effect::Read, open_world: false }];
    let messages = [
        Message { role: Role::User, blocks: vec![Block::Context { text: "Page 1".into() }, Block::Text { text: "Hi".into() }] },
        Message {
            role: Role::Assistant,
            blocks: vec![
                Block::Opaque { wire: Wire::Anthropic, raw: json!({ "type": "thinking", "thinking": "", "signature": "x" }) },
                Block::Opaque { wire: Wire::OpenAi, raw: json!({ "other": 1 }) },
                Block::ToolUse { id: "t1".into(), name: "check".into(), input: json!({}) },
            ],
        },
        Message { role: Role::User, blocks: vec![Block::ToolResult { id: "t1".into(), content: "ok".into(), is_error: false }, Block::Text { text: " ".into() }] },
    ];
    let b = body(&Request { model: "claude-opus-5-5", system: "Be brief", tools: &tools, messages: &messages });
    assert_eq!(b["system"][0]["cache_control"]["type"], "ephemeral");
    assert_eq!(b["tools"][0]["input_schema"]["type"], "object");
    assert_eq!(b["fallbacks"], "default");
    assert_eq!(b["messages"][0]["content"].as_array().unwrap().len(), 2);
    let assistant = b["messages"][1]["content"].as_array().unwrap();
    assert_eq!((assistant.len(), assistant[0]["type"].as_str()), (2, Some("thinking")));
    assert_eq!(b["messages"][2]["content"].as_array().unwrap().len(), 1, "empty text is left out");
    assert!(body(&Request { model: "claude-haiku-5-5", system: "", tools: &[], messages: &messages }).get("fallbacks").is_none());
}

#[test]
fn a_streamed_answer_is_put_together() {
    let s = stream(&[
        ("message_start", json!({ "type": "message_start", "message": { "id": "m" } })),
        ("content_block_start", json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "thinking", "thinking": "", "signature": "" } })),
        ("content_block_delta", json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "signature_delta", "signature": "abc" } })),
        ("content_block_stop", json!({ "type": "content_block_stop", "index": 0 })),
        ("content_block_start", json!({ "type": "content_block_start", "index": 1, "content_block": { "type": "text", "text": "" } })),
        ("content_block_delta", json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "text_delta", "text": "I will " } })),
        ("content_block_delta", json!({ "type": "content_block_delta", "index": 1, "delta": { "type": "text_delta", "text": "check." } })),
        ("content_block_start", json!({ "type": "content_block_start", "index": 2, "content_block": { "type": "tool_use", "id": "t1", "name": "check", "input": {} } })),
        ("content_block_delta", json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "input_json_delta", "partial_json": "{\"pa" } })),
        ("content_block_delta", json!({ "type": "content_block_delta", "index": 2, "delta": { "type": "input_json_delta", "partial_json": "ge\": \"1\"}" } })),
        ("content_block_stop", json!({ "type": "content_block_stop", "index": 2 })),
        ("message_delta", json!({ "type": "message_delta", "delta": { "stop_reason": "tool_use" } })),
        ("message_stop", json!({ "type": "message_stop" })),
    ]);
    assert_eq!(s.text(), "I will check.");
    assert_eq!(s.calling(), vec!["check".to_string()]);
    assert!(s.done);
    let reply = s.finish();
    assert_eq!(reply.stop, Stop::Tools);
    assert_eq!(reply.blocks[0], Block::Opaque { wire: Wire::Anthropic, raw: json!({ "type": "thinking", "thinking": "", "signature": "abc" }) });
    assert_eq!(reply.blocks[2], Block::ToolUse { id: "t1".into(), name: "check".into(), input: json!({ "page": "1" }) });
}

#[test]
fn errors_refusals_and_tools_without_input() {
    let mut s = Stream::default();
    let e = s.event("error", &json!({ "type": "error", "error": { "type": "overloaded_error", "message": "Overloaded" } }).to_string()).unwrap_err();
    assert!(e.contains("Overloaded"));
    let s = stream(&[
        ("content_block_start", json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "tool_use", "id": "t", "name": "list_pages", "input": {} } })),
        ("content_block_stop", json!({ "type": "content_block_stop", "index": 0 })),
        ("message_delta", json!({ "type": "message_delta", "delta": { "stop_reason": "refusal", "stop_details": { "explanation": "No." } } })),
    ]);
    let reply = s.finish();
    assert_eq!(reply.stop, Stop::Refusal("No.".into()));
    assert_eq!(reply.blocks[0], Block::ToolUse { id: "t".into(), name: "list_pages".into(), input: json!({}) });
}
