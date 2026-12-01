use super::*;
use crate::host::ProjectHost;
use crate::provider::Kind;
use openecraft_api::Plugins;
use openecraft_core::sample::demo_project;
use serde_json::json;

/// An answer of the Messages API as it streams in: text, then tool calls.
fn answer(text: &str, calls: &[(&str, &str, Value)]) -> String {
    let mut events = vec![json!({ "type": "message_start", "message": {} })];
    let mut index = 0;
    if !text.is_empty() {
        events.push(json!({ "type": "content_block_start", "index": index, "content_block": { "type": "text", "text": "" } }));
        events.push(json!({ "type": "content_block_delta", "index": index, "delta": { "type": "text_delta", "text": text } }));
        events.push(json!({ "type": "content_block_stop", "index": index }));
        index += 1;
    }
    for (id, name, input) in calls {
        events.push(json!({ "type": "content_block_start", "index": index, "content_block": { "type": "tool_use", "id": id, "name": name, "input": {} } }));
        events.push(json!({ "type": "content_block_delta", "index": index, "delta": { "type": "input_json_delta", "partial_json": input.to_string() } }));
        events.push(json!({ "type": "content_block_stop", "index": index }));
        index += 1;
    }
    let stop = if calls.is_empty() { "end_turn" } else { "tool_use" };
    events.push(json!({ "type": "message_delta", "delta": { "stop_reason": stop } }));
    events.push(json!({ "type": "message_stop" }));
    events.iter().map(|e| format!("event: {}\ndata: {e}\n\n", e["type"].as_str().unwrap())).collect()
}

fn round(agent: &mut Agent, provider: &Provider, host: &mut dyn Host, offer: &Offer, stream: &str) {
    let tools = agent.tools(host, offer);
    let request = agent.request(provider, "key", "sys", &tools).expect("a request is due");
    assert_eq!(request.url, "https://api.anthropic.com/v1/messages");
    for piece in stream.as_bytes().chunks(7) {
        agent.feed(piece);
    }
    agent.end();
}

#[test]
fn reads_run_at_once_and_changes_wait_for_the_user() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let pages = prj.pages.len();
    let provider = Provider::new(Kind::Anthropic, "a");
    let offer = Offer::core();
    let mut approvals = Approvals::default();
    let mut agent = Agent::new(Mode::Agent);
    {
        let mut host = ProjectHost::new(&plugins, &mut prj);
        agent.ask(Some("Page 1 is shown".into()), "Add a page after checking".into());
        round(&mut agent, &provider, &mut host, &offer, &answer("Checking.", &[("t1", "check", json!({})), ("t2", "add_page", json!({ "name": "9" }))]));
        assert!(!agent.advance(&mut host, &offer, &approvals) || agent.waiting().is_some());
        let waiting = agent.waiting().unwrap().clone();
        assert_eq!((waiting.tool.as_str(), waiting.effect), ("add_page", Effect::Change));
        assert!(agent.result("t1").is_some_and(|(text, error)| !error && text.contains("issues")));
        assert!(agent.busy());
        assert!(agent.decide(Allow::Always, &mut host, &offer, &mut approvals));
        assert!(approvals.always.contains("add_page"));
        agent.advance(&mut host, &offer, &approvals);
        assert!(host.changed);
        round(&mut agent, &provider, &mut host, &offer, &answer("Added page 9.", &[]));
        assert!(!agent.busy());
    }
    assert_eq!(prj.pages.len(), pages + 1);
    assert_eq!(agent.messages.len(), 4);
    assert_eq!(agent.messages[3].text(), "Added page 9.");
    assert!(matches!(&agent.messages[0].blocks[0], Block::Context { text } if text == "Page 1 is shown"));
}

#[test]
fn ask_mode_offers_and_runs_only_what_reads() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let pages = prj.pages.len();
    let provider = Provider::new(Kind::Anthropic, "a");
    let offer = Offer::core();
    let approvals = Approvals { everything: true, ..Default::default() };
    let mut agent = Agent::new(Mode::Ask);
    let mut host = ProjectHost::new(&plugins, &mut prj);
    let tools = agent.tools(&host, &offer);
    assert!(tools.iter().all(|t| t.effect == Effect::Read || t.name == "call_tool"));
    assert!(tools.iter().any(|t| t.name == "list_pages"));
    agent.ask(None, "Add a page".into());
    let call = json!({ "name": "add_page", "arguments": {} });
    round(&mut agent, &provider, &mut host, &offer, &answer("", &[("t1", "call_tool", call), ("t2", "find_tools", json!({ "query": "terminal" }))]));
    agent.advance(&mut host, &offer, &approvals);
    assert!(agent.waiting().is_none());
    assert!(agent.result("t1").unwrap().1, "refused in Ask mode");
    assert!(!agent.result("t2").unwrap().1);
    assert!(!host.changed);
    assert_eq!(prj.pages.len(), pages);
}

#[test]
fn skipped_and_stopped_calls_get_results() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = demo_project();
    let provider = Provider::new(Kind::Anthropic, "a");
    let offer = Offer::core();
    let mut approvals = Approvals::default();
    let mut agent = Agent::new(Mode::Agent);
    let mut host = ProjectHost::new(&plugins, &mut prj);
    agent.ask(None, "Two pages".into());
    round(&mut agent, &provider, &mut host, &offer, &answer("", &[("t1", "add_page", json!({})), ("t2", "add_page", json!({})), ("t3", "fly", json!({}))]));
    agent.advance(&mut host, &offer, &approvals);
    agent.decide(Allow::Skip, &mut host, &offer, &mut approvals);
    assert!(agent.result("t1").unwrap().0.contains("did not allow"));
    agent.advance(&mut host, &offer, &approvals);
    assert_eq!(agent.waiting().map(|c| c.id.as_str()), Some("t2"));
    agent.stop();
    assert!(!agent.busy());
    assert!(agent.result("t2").unwrap().0.contains("Stopped"));
    assert!(agent.result("t3").unwrap().0.contains("Stopped"), "calls not run yet get a result too");
    // The next request goes on after the results.
    agent.ask(None, "Go on".into());
    assert_eq!(agent.messages.last().unwrap().role, Role::User);
    assert!(agent.messages.last().unwrap().is_request());
    agent.truncate(0);
    assert!(agent.messages.is_empty());
}

#[test]
fn errors_and_refusals_end_the_request() {
    let provider = Provider::new(Kind::Anthropic, "a");
    let mut agent = Agent::new(Mode::Agent);
    agent.ask(None, "Hi".into());
    agent.request(&provider, "k", "sys", &[]).unwrap();
    agent.feed(b"event: error\ndata: {\"type\":\"error\",\"error\":{\"message\":\"Overloaded\"}}\n\n");
    assert!(!agent.busy());
    assert!(agent.notice.as_deref().unwrap().contains("Overloaded"));
    agent.ask(None, "Again".into());
    agent.request(&provider, "k", "sys", &[]).unwrap();
    agent.feed(b"event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"refusal\"}}\n\n");
    agent.end();
    assert!(agent.notice.as_deref().unwrap().contains("declined"));
    assert_eq!(agent.messages.len(), 1, "the declined answer is not kept");
    assert!(system("Tools.", Mode::Ask, "German").contains("Ask mode"));
}

#[test]
fn the_rounds_of_a_request_are_limited() {
    let provider = Provider::new(Kind::Anthropic, "a");
    let mut agent = Agent::new(Mode::Agent);
    agent.ask(None, "Loop".into());
    for _ in 0..MAX_ROUNDS {
        assert!(agent.request(&provider, "k", "", &[]).is_some());
        agent.fail("x".into());
        agent.due = true;
    }
    assert!(agent.request(&provider, "k", "", &[]).is_none());
    assert!(agent.notice.as_deref().unwrap().contains("Stopped after"));
}
