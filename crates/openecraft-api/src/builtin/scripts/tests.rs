use super::*;
use crate::builtin::testing::{new_session, run};

fn note() -> Value {
    json!({ "definition": { "name": "note", "help": "Writes a note", "params": [{ "name": "text", "kind": "str", "help": "" }],
        "steps": [{ "command": "list_pages", "result": "pages" }, { "command": "add_text", "args": { "page": { "=": "pages[1].name" }, "x": 1, "y": 2, "text": { "=": "text" } } }] } })
}

#[test]
fn a_stored_script_is_a_command_until_it_is_deleted() {
    let mut s = new_session();
    assert_eq!(run(&mut s, "define_script", note()).unwrap(), json!({ "command": "script_note", "replaced": false }));
    assert_eq!(run(&mut s, "define_script", note()).unwrap()["replaced"], true);
    let listed = run(&mut s, "list_scripts", json!({})).unwrap();
    assert_eq!(listed["scripts"][0]["command"], "script_note");
    // What is listed can be stored again.
    run(&mut s, "define_script", json!({ "definition": listed["scripts"][0]["definition"] })).unwrap();
    let mut prj = s.project().unwrap().clone();
    let command = s.plugins.command_of(&prj, "script_note").unwrap();
    assert_eq!((&*command.help, command.params.len()), ("Writes a note", 1));
    s.plugins.run(&command, &mut prj, json!({ "text": "Hi" }).as_object().unwrap()).unwrap();
    assert_eq!(prj.pages[0].texts.last().unwrap().text, "Hi");
    run(&mut s, "delete_script", json!({ "name": "note" })).unwrap();
    assert!(s.plugins.command_of(s.project().unwrap(), "script_note").is_none());
    assert!(run(&mut s, "delete_script", json!({ "name": "note" })).unwrap_err().contains("note"));
}

#[test]
fn an_invalid_script_is_not_kept() {
    let mut s = new_session();
    let mut bad = note();
    bad["definition"]["steps"][1]["command"] = json!("no_such_command");
    assert!(run(&mut s, "define_script", bad).unwrap_err().contains("Step 1"));
    // A command of a plugin that is switched off cannot be called either.
    s.plugins.set_enabled("drawing", false);
    assert!(run(&mut s, "define_script", note()).unwrap_err().contains("add_text"));
    s.plugins.set_enabled("drawing", true);
    run(&mut s, "define_script", note()).unwrap();
    assert_eq!(s.project().unwrap().scripts.len(), 1);
}
