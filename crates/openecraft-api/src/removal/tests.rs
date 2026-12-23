use crate::builtin::testing::{new_session, run};
use crate::external::External;
use crate::params::Text;
use crate::{Info, Origin};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// An external plugin with a check for deleted pages that answers `answer`, and the requests it got.
fn keeper(answer: Result<Value, String>) -> (External, Arc<Mutex<Vec<Value>>>) {
    let info = Info { id: "keeper".into(), name: Text::Owned("Keeper".into()), version: "1".into(), description: Text::Owned(String::new()) };
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    let plugin = External::new(info, Arc::new(move |request: &Value| {
        if request["method"] == "describe" {
            return Ok(json!({ "before_removal": [{ "name": "keep_pages", "title": "Page keeper", "kinds": ["page"] }] }));
        }
        seen.lock().unwrap().push(request.clone());
        answer.clone()
    }));
    (plugin, log)
}

fn step(answer: Result<Value, String>) -> (Result<Value, String>, usize, Vec<Value>, usize) {
    let mut s = new_session();
    let prj = s.project_mut().unwrap();
    let id = prj.new_id();
    let mut page = prj.pages[0].clone();
    (page.id, page.name) = (id, "2".into());
    prj.pages.push(page);
    let pages = s.project().unwrap().pages.len();
    let (plugin, log) = keeper(answer);
    s.plugins.add(&plugin, Origin::External("keeper".into())).unwrap();
    // Another kind of object, and a step that deletes nothing, ask nobody.
    let text = run(&mut s, "add_text", json!({ "page": "2", "x": 1, "y": 2, "text": "A" })).unwrap();
    run(&mut s, "delete_items", json!({ "page": "2", "ids": [text["id"]] })).unwrap();
    assert!(log.lock().unwrap().is_empty());
    let mut prj = s.project().unwrap().clone();
    let mut history = openecraft_core::history::History::new(&prj);
    let args = json!({ "page": "2" });
    let command = s.plugins.command("delete_page").unwrap();
    let ran = s.plugins.run_txn(command, &mut history, &mut prj, openecraft_core::engine::Origin::Cli, false, args.as_object().unwrap()).map(|(v, _)| v);
    let requests = log.lock().unwrap().clone();
    (ran, pages - prj.pages.len(), requests, history.log().entries().len())
}

#[test]
fn a_plugin_refuses_the_deletion_of_a_page() {
    let (ran, gone, requests, steps) = step(Ok(json!({ "refuse": "Page 2 is in use" })));
    let e = ran.unwrap_err();
    assert!(e.contains("Page keeper") && e.contains("Page 2 is in use"), "{e}");
    assert_eq!((gone, steps), (0, 0), "the page stays and there is no step");
    assert_eq!(requests.len(), 1);
    assert_eq!((&requests[0]["method"], &requests[0]["name"]), (&json!("before_removal"), &json!("keep_pages")));
    assert_eq!(requests[0]["removed"]["page"].as_array().unwrap().len(), 1);
    assert!(requests[0]["removed"].get("text").is_none());
    assert_eq!(requests[0]["project"]["pages"].as_array().unwrap().len(), 2, "the project before the step");
}

#[test]
fn a_deletion_nobody_refuses_is_made() {
    let (ran, gone, requests, steps) = step(Ok(json!({})));
    assert!(ran.unwrap().get("removal_checks_failed").is_none());
    assert_eq!((gone, requests.len(), steps), (1, 1, 1));
}

#[test]
fn a_check_that_fails_lets_the_deletion_through_and_is_named() {
    let (ran, gone, _, _) = step(Err("no answer".into()));
    let value = ran.unwrap();
    assert!(value["removal_checks_failed"][0].as_str().unwrap().contains("no answer"), "{value}");
    assert_eq!(gone, 1);
}
